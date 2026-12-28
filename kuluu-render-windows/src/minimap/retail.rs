use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use ffxi_dat::main_dll::{MainDll, ZoneMapRecord};
use ffxi_dat::map_image::{parse_graphic, scan_graphics, GraphicFlag};

use kuluu_render_core::map_state::{SelfFloorMapNumber, SelfFloorMapNumberSet, MAP_SHEET_PX};
use kuluu_render_core::snapshot::SceneState;

use super::{MinimapAabb, MinimapState, RetailStatus};

/// The zone-map table of the install currently wired as [`MinimapDatRoot`],
/// keyed on the root so a launcher install switch re-reads it (as
/// `scheduler_runtime::adopt_action_dat_root` does for the action tables).
#[derive(Resource, Default)]
pub struct MapCalibration {
    root: Option<std::path::PathBuf>,
    dll: Option<std::sync::Arc<MainDll>>,
}

impl MapCalibration {
    pub fn event_record(
        &mut self,
        root: &MinimapDatRoot,
        zone: u16,
        submap: i16,
    ) -> Option<(u8, ZoneMapRecord)> {
        let dll = self.ensure_dll(root.0.as_ref()?.root())?;
        let rows = dll.zone_maps(zone);
        let floor = u8::try_from(submap).ok();
        let index = rows
            .iter()
            .position(|row| Some(row.sub_zone_id) == floor)
            .or_else(|| rows.iter().position(|row| row.sub_zone_id == 0))?;
        Some((u8::try_from(index).ok()?, rows[index]))
    }

    pub(crate) fn ensure_dll(&mut self, root: &std::path::Path) -> Option<std::sync::Arc<MainDll>> {
        if self.root.as_deref() != Some(root) {
            self.root = Some(root.to_path_buf());
            self.dll = kuluu_render_core::dat_root::main_dll_for_root(root);
        }
        self.dll.clone()
    }
}

/// How the zone map under the player is drawn, from its zone-map row.
///
/// A row that names no map key item is a route chart: in game 30261102_0 these
/// are exactly the vessel zones (1, 3, 46, 47, 58, 59 and 220 to 228). On the
/// ferry, airship and Manaclipper the reference shows the whole chart with no
/// position marker, grid label or Map side menu, and draws no compass
/// (docs/ferry-paired-observations-survey-67d9-p9-20261205.json,
/// docs/port-jeuno-airship-crossing-observations-20261122.json).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ZoneMapKind {
    /// No zone-map row applies to the position.
    #[default]
    None,
    /// A key-item map with a grid, a position and markers.
    Gridded,
    /// A whole-route chart without a position.
    RouteChart,
}

impl ZoneMapKind {
    pub fn of(record: Option<&ZoneMapRecord>) -> Self {
        match record {
            None => Self::None,
            Some(rec) if rec.key_item.is_some() => Self::Gridded,
            Some(_) => Self::RouteChart,
        }
    }
}

/// The zone map under the player and the grid cell on it. The clock label,
/// the Map window image and `<pos>` all read this one selection, as the
/// reference's label, open and availability paths share one query
/// (docs/map-cell-selection-observations.md).
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct CurrentMapCell {
    pub zone: Option<u16>,
    /// The collision object's map number, 0 when nothing was hit.
    pub map_number: u8,
    /// The zone-map row whose sub id equals `map_number`.
    pub record: Option<ZoneMapRecord>,
    /// `None` when no row matches or the row names no map key item; the
    /// label is then `(?-?)`.
    pub cell: Option<(char, i16)>,
    /// A map row applies to the position: the exact row, else the zone's sub 0
    /// row. The current-area Map window refuses when this is false.
    pub available: bool,
    /// The kind of the row that applies: the exact row, else the sub 0 row.
    pub kind: ZoneMapKind,
}

impl CurrentMapCell {
    pub fn select(zone: u16, map_number: u8, records: &[ZoneMapRecord], feet: Vec3) -> Self {
        let record = records
            .iter()
            .find(|rec| rec.zone_id == zone && rec.sub_zone_id == map_number)
            .copied();
        let cell = record
            .filter(|rec| rec.key_item.is_some())
            .map(|rec| zone_map_to_aabb(&rec).world_to_grid(feet));
        let applied = record.or_else(|| {
            records
                .iter()
                .find(|rec| rec.zone_id == zone && rec.sub_zone_id == 0)
                .copied()
        });
        Self {
            zone: Some(zone),
            map_number,
            record,
            cell,
            available: applied.is_some(),
            kind: ZoneMapKind::of(applied.as_ref()),
        }
    }

    /// The map under the player is a route chart.
    pub fn route_chart(&self) -> bool {
        self.kind == ZoneMapKind::RouteChart
    }

    /// The position is in a zone and no map row applies to it.
    pub fn no_applicable_map(&self) -> bool {
        self.zone.is_some() && !self.available
    }

    /// The `(%c-%d)` text the clock and `<pos>` print, `None` for `(?-?)`.
    pub fn label(&self) -> Option<String> {
        self.cell.map(|(col, row)| format!("({col}-{row})"))
    }
}

/// Whether the player lacks the map key item of the zone map under them. The
/// reference's Map window prints `You do not possess a map of <zone>.` and
/// draws a blank parchment stamped NO MAP when the key item is missing
/// (docs/map-ownership-observations.md). A row that names no key item, or no
/// row at all, gates nothing.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapOwnership {
    /// The key item the current map row names.
    pub key_item: Option<u16>,
    /// The player does not own [`Self::key_item`].
    pub no_map: bool,
}

impl MapOwnership {
    pub fn of(record: Option<&ZoneMapRecord>, owned_key_items: &[u16]) -> Self {
        let key_item = record.and_then(|rec| rec.key_item);
        Self {
            key_item,
            no_map: key_item.is_some_and(|ki| !owned_key_items.contains(&ki)),
        }
    }
}

/// Publishes [`MapOwnership`]. Its readers order after this set.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct MapOwnershipSet;

/// Publishes [`MapOwnership`] from the current map row and the session's key
/// items, so a key item change or a zone change re-evaluates it.
pub fn update_map_ownership(
    scene_state: Res<SceneState>,
    current: Res<CurrentMapCell>,
    mut ownership: ResMut<MapOwnership>,
) {
    ownership.set_if_neq(MapOwnership::of(
        current.record.as_ref(),
        &scene_state.snapshot.key_items,
    ));
}

/// Publishes [`CurrentMapCell`]. Its readers order after this set.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CurrentMapCellSet;

pub fn zone_map_to_aabb(rec: &ZoneMapRecord) -> MinimapAabb {
    let size = rec.size as f32;
    let off_x = rec.x_offset as f32;
    let off_y = rec.y_offset as f32;
    let min_x = -size * (0.5 - off_x) / MAP_SHEET_PX;
    let min_y = size * (0.5 + off_y) / MAP_SHEET_PX;
    MinimapAabb {
        min: Vec2::new(min_x, min_y),
        max: Vec2::new(min_x + size, min_y + size),
    }
}

/// Project the event's east and north milli-units onto the integer map sheet.
/// The marker store uses world coordinates so both map surfaces share it.
/// See `docs/bastok-opening-map-observations.md` for the November projection.
pub fn event_marker_world(record: &ZoneMapRecord, east: i32, north: i32) -> kuluu_snapshot::Vec3 {
    let scale = MAP_SHEET_PX / f32::from(record.size);
    let offset = |milli: i32| (milli as f32 * 0.001 * scale + 0.5).trunc();
    let sheet = Vec2::new(
        offset(east) - f32::from(record.x_offset),
        -offset(north) - f32::from(record.y_offset),
    );
    let world = zone_map_to_aabb(record).uv_to_world(sheet / MAP_SHEET_PX);
    kuluu_snapshot::Vec3 {
        x: world.x,
        y: 0.0,
        z: world.y,
    }
}

/// Decode the map image one [`ZoneMapRecord`] names, calibrated from that same
/// record. Taking both from one row is the point: the record's `file_id` and its
/// offsets describe the same picture, whereas the POLUtils map table is keyed on
/// a dense ordinal that does not line up with `sub_zone_id` — a quarter of the
/// zones number their maps from 1 (kuluu-bqm5).
pub fn load_zone_map_image(
    dat_root: &ffxi_dat::DatRoot,
    rec: &ZoneMapRecord,
    images: &mut Assets<Image>,
) -> Option<(Handle<Image>, MinimapAabb)> {
    let path = dat_root.resolve(rec.file_id).ok()?.path_under(dat_root);
    let bytes = std::fs::read(&path).ok()?;
    let graphic = scan_graphics(&bytes).max_by_key(|g| g.width * g.height)?;
    let mut image = Image::new(
        Extent3d {
            width: graphic.width,
            height: graphic.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        graphic.rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = bevy::image::ImageSampler::linear();
    Some((images.add(image), zone_map_to_aabb(rec)))
}

#[derive(Resource, Default, Clone)]
pub struct MinimapDatRoot(pub Option<std::sync::Arc<ffxi_dat::DatRoot>>);

/// The chosen map, carrying its own file id and calibration so the decode below
/// cannot pair the image with a different zone's box.
#[derive(Message, Debug, Clone, Copy)]
pub struct LoadRetailMapRequest {
    pub record: ZoneMapRecord,
}

pub struct RetailBackendPlugin;

impl Plugin for RetailBackendPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MinimapDatRoot>()
            .init_resource::<MapCalibration>()
            .init_resource::<CurrentMapCell>()
            .init_resource::<MapOwnership>()
            .init_resource::<SelfFloorMapNumber>()
            .add_message::<LoadRetailMapRequest>()
            .add_systems(
                Update,
                update_current_map_cell
                    .in_set(CurrentMapCellSet)
                    .after(kuluu_render_core::schedule_sets::ActorPresentationSet::Camera)
                    .after(SelfFloorMapNumberSet),
            )
            .add_systems(
                Update,
                update_map_ownership
                    .in_set(MapOwnershipSet)
                    .after(CurrentMapCellSet),
            )
            .add_systems(
                Update,
                (
                    auto_load_retail_for_zone_system,
                    process_load_retail_map_requests,
                )
                    .chain()
                    .after(CurrentMapCellSet),
            );
    }
}

/// Re-selects the map whenever the zone, the player's position or the map
/// number under the feet changes. The reference re-reads the position on every
/// call and keeps no zone-in choice. The camera set runs after the self pose
/// settles, and [`SelfFloorMapNumberSet`] writes this frame's map number first.
pub fn update_current_map_cell(
    scene_state: Res<SceneState>,
    dat_root: Res<MinimapDatRoot>,
    floor: Res<SelfFloorMapNumber>,
    self_q: Query<&Transform, With<kuluu_render_core::components::IsSelf>>,
    mut calib: ResMut<MapCalibration>,
    mut current: ResMut<CurrentMapCell>,
    mut evaluated: Local<Option<(u16, Vec3, bool)>>,
) {
    let Some(zone) = scene_state.snapshot.zone_id.filter(|&z| z != 0) else {
        *evaluated = None;
        current.set_if_neq(CurrentMapCell::default());
        return;
    };
    let feet = self_q.single().map_or_else(
        |_| kuluu_render_core::coords::ffxi_to_bevy(scene_state.snapshot.self_pos.pos),
        |tf| tf.translation,
    );
    // A house interior keeps the zone id of the town around it, so a town cell
    // would be read from interior coordinates.
    let in_house = scene_state.snapshot.self_in_mog_house();
    if *evaluated == Some((zone, feet, in_house)) && !floor.is_changed() {
        return;
    }
    *evaluated = Some((zone, feet, in_house));
    let map_number = floor.0;
    let dll_rows = dat_root
        .0
        .as_ref()
        .and_then(|root| calib.ensure_dll(root.root()))
        .map(|dll| dll.zone_maps(zone));
    let dll_present = dll_rows.is_some();
    let records = dll_rows.unwrap_or_default();
    let mut selected = CurrentMapCell::select(zone, map_number, &records, feet);
    // Without the game DLL no row can be judged, so nothing is refused.
    selected.available |= !dll_present;
    if in_house {
        selected.cell = None;
    }
    current.set_if_neq(selected);
}

fn graphic_flags_present(bytes: &[u8]) -> Vec<String> {
    let mut found = Vec::new();
    let mut i = 0usize;
    while i + 61 <= bytes.len() {
        let bmi = u32::from_le_bytes([bytes[i + 17], bytes[i + 18], bytes[i + 19], bytes[i + 20]]);
        if bmi == 40 {
            if let Some(gf) = GraphicFlag::from_u8(bytes[i]) {
                let width = i32::from_le_bytes([
                    bytes[i + 21],
                    bytes[i + 22],
                    bytes[i + 23],
                    bytes[i + 24],
                ]);
                let height = i32::from_le_bytes([
                    bytes[i + 25],
                    bytes[i + 26],
                    bytes[i + 27],
                    bytes[i + 28],
                ]);
                let bit_count = u16::from_le_bytes([bytes[i + 31], bytes[i + 32]]);
                let compression = u32::from_le_bytes([
                    bytes[i + 33],
                    bytes[i + 34],
                    bytes[i + 35],
                    bytes[i + 36],
                ]);
                let why = match parse_graphic(&bytes[i..]) {
                    Ok(Some(_)) => "ok".to_string(),
                    Ok(None) => "skipped".to_string(),
                    Err(e) => e.to_string(),
                };
                found.push(format!(
                    "{gf:?}(w={width} h={height} bpp={bit_count} compr={compression}): {why}"
                ));
                if found.len() >= 3 {
                    break;
                }
            }
        }
        i += 1;
    }
    found
}

/// Loads the image of [`CurrentMapCell::record`], again whenever the record
/// changes. Where no row matches, the zone's first map stays as Kuluu's
/// fallback; what the reference draws there is unobserved.
pub fn auto_load_retail_for_zone_system(
    scene_state: Res<SceneState>,
    dat_root: Res<MinimapDatRoot>,
    current: Res<CurrentMapCell>,
    mut calib: ResMut<MapCalibration>,
    mut state: ResMut<MinimapState>,
    mut writer: MessageWriter<LoadRetailMapRequest>,
    mut requested: Local<Option<(u16, Option<ZoneMapRecord>)>>,
) {
    let Some(zone_id) = scene_state.snapshot.zone_id else {
        return;
    };
    if zone_id == 0 {
        return;
    }

    // The zone-map table is keyed by zone id, which inside the Mog House still
    // names the surrounding city — there is no retail map for the interior, so
    // drop retail mode and let the TopDown cull-bake re-bake from the MH geometry.
    if scene_state.snapshot.myroom.is_some() {
        *requested = None;
        if state.retail_image.is_some() {
            state.retail_image = None;
            state.retail_aabb = None;
            state.retail_status =
                RetailStatus::Failed("inside the Mog House (TopDown fallback)".into());
        }
        return;
    }

    let same_zone = state.retail_zone == Some(zone_id);
    let selected = current.record.filter(|rec| rec.zone_id == zone_id);
    let selection = (zone_id, selected);
    if same_zone
        && *requested == Some(selection)
        && !matches!(state.retail_status, RetailStatus::Idle)
    {
        return;
    }

    if !same_zone && state.retail_image.is_some() {
        *requested = None;
        state.retail_image = None;
        state.retail_aabb = None;
    }

    if state.retail_failed_zones.contains(&zone_id) {
        return;
    }
    let Some(root) = dat_root.0.clone() else {
        state.retail_failed_zones.insert(zone_id);
        state.retail_zone = Some(zone_id);
        state.retail_status =
            RetailStatus::Failed("no DAT root configured (FFXI_DAT_PATH unset?)".into());
        return;
    };
    let Some(dll) = calib.ensure_dll(root.root()) else {
        state.retail_failed_zones.insert(zone_id);
        state.retail_zone = Some(zone_id);
        state.retail_status = RetailStatus::Failed("FFXiMain.dll not readable".into());
        return;
    };
    let Some(record) = selected.or_else(|| dll.zone_maps(zone_id).first().copied()) else {
        state.retail_failed_zones.insert(zone_id);
        state.retail_zone = Some(zone_id);
        state.retail_status = RetailStatus::Failed(format!(
            "zone {zone_id} ships no map in the FFXiMain zone-map table"
        ));
        return;
    };
    *requested = Some(selection);
    writer.write(LoadRetailMapRequest { record });
}

pub fn process_load_retail_map_requests(
    mut events: MessageReader<LoadRetailMapRequest>,
    dat_root: Res<MinimapDatRoot>,
    mut state: ResMut<MinimapState>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(dat_root) = dat_root.0.as_ref() else {
        return;
    };

    for req in events.read() {
        let rec = req.record;
        let Some((handle, aabb)) = load_zone_map_image(dat_root, &rec, &mut images) else {
            let why = describe_map_load_failure(dat_root, rec.file_id);
            warn!(
                "minimap/retail: zone {} map {} (file {}): {}",
                rec.zone_id, rec.sub_zone_id, rec.file_id, why
            );
            state.retail_image = None;
            state.retail_aabb = None;
            state.retail_zone = Some(rec.zone_id);
            state.retail_status = RetailStatus::Failed(why);
            continue;
        };

        info!(
            "minimap/retail: loaded zone {} map {} (file {}, {} yalms across)",
            rec.zone_id, rec.sub_zone_id, rec.file_id, rec.size,
        );

        state.retail_image = Some(handle);
        state.retail_zone = Some(rec.zone_id);
        state.retail_status = RetailStatus::Loaded;
        // Never fall back to `state.aabb`: a top-down bake's extent is a
        // different world box, and drawing the retail picture against it puts
        // every marker off the map (kuluu-bqm5).
        state.retail_aabb = Some(aabb);
    }
}

/// Why a map DAT would not decode, for the `//minimap` status line.
fn describe_map_load_failure(dat_root: &ffxi_dat::DatRoot, file_id: u32) -> String {
    let path = match dat_root.resolve(file_id) {
        Ok(loc) => loc.path_under(dat_root),
        Err(e) => return format!("file_id {file_id} unresolved in DAT tree: {e}"),
    };
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => return format!("read failed: {}: {e}", path.display()),
    };
    let flags = graphic_flags_present(&bytes);
    if flags.is_empty() {
        "no Graphic chunk found in DAT".to_string()
    } else {
        format!(
            "no decodable Graphic chunk; flags present: [{}]",
            flags.join(", ")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Selbina at its arrival point stands a third of a sheet pixel below the
    /// row 7 line, which the rounding to a whole pixel puts it on.
    #[test]
    fn the_grid_cell_rounds_the_position_to_a_sheet_pixel() {
        let selbina = super::zone_map_to_aabb(&ffxi_dat::main_dll::ZoneMapRecord {
            area_index: 0,
            zone_id: 248,
            sub_zone_id: 0,
            file_id: 0,
            key_item: None,
            size: 640,
            x_offset: -256,
            y_offset: -288,
        });
        let cell =
            |east: f32, north: f32| selbina.world_to_grid(bevy::math::Vec3::new(east, 0.0, -north));
        assert_eq!(cell(17.98, 99.83), ('H', 7));
        assert_eq!(cell(17.98, 100.7), ('H', 6));
        assert_eq!(cell(46.0, -47.5), ('I', 10));
    }

    fn temp_root(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "kuluu-render-map-calibration-{tag}-{}",
            std::process::id()
        ))
    }

    /// Clock labels the reference showed on 2026-11-14 (game 30261102_0) at
    /// server positions, with each zone's row from the November zone-map table.
    #[test]
    fn grid_cells_match_the_reference_clock_labels() {
        let cases = [
            // Southern San d'Oria, Leathercraft guild.
            (230, 640, -288, -272, (-187.5, 15.5), ('D', 8)),
            // Beaucedine Glacier.
            (111, 2560, -256, -256, (-247.9, 260.2), ('F', 6)),
            // Lower Jeuno control case.
            (245, 640, -288, -208, (-18.3, 13.2), ('I', 6)),
        ];
        for (zone_id, size, x_offset, y_offset, (x, z), want) in cases {
            let rec = ZoneMapRecord {
                area_index: 0,
                zone_id,
                sub_zone_id: 0,
                file_id: 0,
                key_item: None,
                size,
                x_offset,
                y_offset,
            };
            let world =
                kuluu_render_core::coords::ffxi_to_bevy(kuluu_snapshot::Vec3 { x, y: z, z: 0.0 });
            assert_eq!(
                zone_map_to_aabb(&rec).world_to_grid(world),
                want,
                "zone {zone_id}"
            );
        }
    }

    /// Points on both sides of a cell edge, in the quarters where the reference's rounding moves
    /// the edge (docs/shadow-map-cell-light-fade-rules-static-read-implement-084c-w715-20261226.json,
    /// `map_cell`). The first Selbina point is a paired reading; the rest follow the rule.
    #[test]
    fn a_cell_edge_lies_where_the_reference_rounds_it() {
        let selbina = (248, 640, -256, -288);
        let southern_sandoria = (230, 640, -288, -272);
        let beaucedine = (111, 2560, -256, -256);
        let cases = [
            (selbina, (17.752, 59.993), "(H-8)"),
            (selbina, (17.752, 60.6), "(H-8)"),
            (selbina, (17.752, 60.65), "(H-7)"),
            (selbina, (19.3, 0.0), "(H-9)"),
            (selbina, (19.4, 0.0), "(I-9)"),
            (southern_sandoria, (-61.8, 40.6), "(H-8)"),
            (southern_sandoria, (-61.9, 40.7), "(G-7)"),
            (beaucedine, (-87.4, 82.4), "(H-8)"),
            (beaucedine, (-87.6, 82.6), "(G-7)"),
        ];
        for ((zone_id, size, x_offset, y_offset), (x, north), want) in cases {
            let rows = [ZoneMapRecord {
                area_index: 0,
                zone_id,
                sub_zone_id: 0,
                file_id: 0,
                key_item: Some(1),
                size,
                x_offset,
                y_offset,
            }];
            let feet = server_to_bevy(x, 0.0, north);
            let got = CurrentMapCell::select(zone_id, 0, &rows, feet).label();
            assert_eq!(got.as_deref(), Some(want), "zone {zone_id} at {x}, {north}");
        }
    }

    /// Positions off the sheet, by the same static rule: no reading of the reference off the sheet
    /// exists. The division runs toward zero, so the first 32 px left of the border still read A.
    #[test]
    fn a_position_off_the_sheet_reads_past_the_grid() {
        let selbina = [ZoneMapRecord {
            area_index: 0,
            zone_id: 248,
            sub_zone_id: 0,
            file_id: 0,
            key_item: Some(1),
            size: 640,
            x_offset: -256,
            y_offset: -288,
        }];
        let cases = [
            ((400.0, 0.0), "(R-9)"),
            ((-330.0, 0.0), "(A-9)"),
            ((0.0, 400.0), "(H-0)"),
            ((0.0, -400.0), "(H-19)"),
            ((0.0, 900.0), "(H--13)"),
        ];
        for ((x, north), want) in cases {
            let feet = server_to_bevy(x, 0.0, north);
            let got = CurrentMapCell::select(248, 0, &selbina, feet).label();
            assert_eq!(got.as_deref(), Some(want), "at {x}, {north}");
        }
    }

    /// Two rows shaped like Garlaige Citadel's sub 1 and sub 2. Their
    /// boxes overlap, so containment cannot tell them apart.
    fn garlaige_rows() -> [ZoneMapRecord; 2] {
        let row = |sub_zone_id, size, x_offset, y_offset| ZoneMapRecord {
            area_index: 0,
            zone_id: 200,
            sub_zone_id,
            file_id: 0,
            key_item: Some(402),
            size,
            x_offset,
            y_offset,
        };
        [row(1, 1280, -256, -256), row(2, 1024, -256, -256)]
    }

    /// A server position (x, height, z) as a Bevy point.
    fn server_to_bevy(x: f32, height: f32, z: f32) -> Vec3 {
        kuluu_render_core::coords::ffxi_to_bevy(kuluu_snapshot::Vec3 { x, y: z, z: height })
    }

    #[test]
    fn the_map_number_picks_the_row_with_that_sub_id_only() {
        let rows = garlaige_rows();
        let feet = server_to_bevy(0.0, 0.0, 0.0);
        assert!(rows.iter().all(|rec| {
            let aabb = zone_map_to_aabb(rec);
            aabb.world_to_uv_or_offscreen(feet).is_some()
        }));
        for rec in rows {
            let got = CurrentMapCell::select(200, rec.sub_zone_id, &rows, feet);
            assert_eq!(got.record, Some(rec));
            assert_eq!(got.cell, Some(zone_map_to_aabb(&rec).world_to_grid(feet)));
        }
        let none = CurrentMapCell::select(200, 0, &rows, feet);
        assert_eq!((none.record, none.cell, none.label()), (None, None, None));
        let mut ungated = rows;
        ungated[0].key_item = None;
        let got = CurrentMapCell::select(200, 1, &ungated, feet);
        assert_eq!((got.record, got.cell), (Some(ungated[0]), None));
    }

    #[test]
    fn no_applicable_row_is_unavailable_unless_sub_zero_exists() {
        let row = ZoneMapRecord {
            area_index: 0,
            zone_id: 200,
            sub_zone_id: 3,
            file_id: 0,
            key_item: Some(402),
            size: 512,
            x_offset: 0,
            y_offset: 0,
        };
        let feet = Vec3::ZERO;
        let exact = CurrentMapCell::select(200, 3, &[row], feet);
        assert!(exact.available && !exact.no_applicable_map());
        let miss = CurrentMapCell::select(200, 0, &[row], feet);
        assert!(miss.no_applicable_map(), "no row for map number 0");
        let other_zone = CurrentMapCell::select(201, 3, &[row], feet);
        assert!(other_zone.no_applicable_map());
        let sub0 = ZoneMapRecord {
            sub_zone_id: 0,
            ..row
        };
        let fallback = CurrentMapCell::select(200, 9, &[row, sub0], feet);
        assert!(fallback.available && fallback.record.is_none());
        assert!(!CurrentMapCell::default().no_applicable_map());
    }

    #[test]
    fn the_row_that_applies_sets_the_map_kind() {
        let [gridded, _] = garlaige_rows();
        let chart = ZoneMapRecord {
            zone_id: 223,
            sub_zone_id: 0,
            key_item: None,
            ..gridded
        };
        let feet = Vec3::ZERO;
        assert_eq!(
            CurrentMapCell::select(200, 1, &[gridded], feet).kind,
            ZoneMapKind::Gridded
        );
        let cabin = CurrentMapCell::select(223, 0, &[chart], feet);
        assert!(cabin.route_chart());
        assert_eq!(cabin.label(), None, "a route chart has no grid position");
        assert!(
            CurrentMapCell::select(223, 4, &[chart], feet).route_chart(),
            "a map number without a row takes the sub 0 chart"
        );
        let nowhere = CurrentMapCell::select(200, 0, &[gridded], feet);
        assert_eq!(nowhere.kind, ZoneMapKind::None);
        assert_eq!(CurrentMapCell::default().kind, ZoneMapKind::None);
    }

    #[test]
    fn a_map_row_without_its_key_item_is_no_map() {
        let [with_ki, _] = garlaige_rows();
        let ungated = ZoneMapRecord {
            key_item: None,
            ..with_ki
        };
        let ki = with_ki.key_item.expect("the Garlaige row names a key item");
        assert!(MapOwnership::of(Some(&with_ki), &[]).no_map);
        assert!(MapOwnership::of(Some(&with_ki), &[ki + 1]).no_map);
        assert!(!MapOwnership::of(Some(&with_ki), &[3, ki]).no_map);
        assert!(!MapOwnership::of(Some(&ungated), &[]).no_map);
        assert!(!MapOwnership::of(None, &[]).no_map);
    }

    #[test]
    fn a_key_item_change_reevaluates_ownership() {
        let [row, _] = garlaige_rows();
        let ki = row.key_item.unwrap();
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .insert_resource(CurrentMapCell {
                zone: Some(200),
                record: Some(row),
                ..default()
            })
            .init_resource::<MapOwnership>()
            .add_systems(Update, update_map_ownership);
        app.update();
        assert!(app.world().resource::<MapOwnership>().no_map);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .key_items
            .push(ki);
        app.update();
        assert!(!app.world().resource::<MapOwnership>().no_map);
    }

    #[test]
    fn a_missing_floor_releases_its_predecessor_and_allows_returning() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = MainDll::load(root.root()).expect("zone map table");
        let records = dll.zone_maps(200);
        let first = records[0];
        let missing = ZoneMapRecord {
            file_id: u32::MAX,
            ..records[1]
        };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<SceneState>()
            .init_resource::<Assets<Image>>()
            .init_resource::<MinimapState>()
            .insert_resource(crate::minimap::MinimapMode::Retail)
            .init_resource::<MapCalibration>()
            .init_resource::<CurrentMapCell>()
            .insert_resource(MinimapDatRoot(Some(std::sync::Arc::new(root))))
            .add_message::<LoadRetailMapRequest>()
            .add_systems(
                Update,
                (
                    auto_load_retail_for_zone_system,
                    process_load_retail_map_requests,
                    crate::minimap::update_minimap_image_source,
                )
                    .chain(),
            );
        let widget = app
            .world_mut()
            .spawn((crate::minimap::MinimapImage, ImageNode::default()))
            .id();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_id = Some(first.zone_id);
        for record in [first, missing, missing, first] {
            app.world_mut().resource_mut::<CurrentMapCell>().record = Some(record);
            app.update();
            let state = app.world().resource::<MinimapState>();
            let image = &app.world().get::<ImageNode>(widget).unwrap().image;
            if record == missing {
                assert!(matches!(state.retail_status, RetailStatus::Failed(_)));
                assert!(state.retail_image.is_none() && state.retail_aabb.is_none());
                assert_eq!(image, &bevy::image::TRANSPARENT_IMAGE_HANDLE);
            } else {
                assert_eq!(state.retail_status, RetailStatus::Loaded);
                assert_eq!(state.retail_image.as_ref(), Some(image));
                assert_eq!(state.retail_aabb, Some(zone_map_to_aabb(&record)));
            }
        }
    }

    #[test]
    fn ensure_dll_retries_when_the_root_changes() {
        let mut calib = MapCalibration::default();
        let missing_a = temp_root("missing-a");
        let missing_b = temp_root("missing-b");
        assert!(calib.ensure_dll(&missing_a).is_none());
        assert_eq!(calib.root.as_deref(), Some(missing_a.as_path()));
        assert!(calib.ensure_dll(&missing_b).is_none());
        assert_eq!(
            calib.root.as_deref(),
            Some(missing_b.as_path()),
            "a new root is tried even after the previous one failed"
        );
    }

    #[test]
    fn swapping_the_root_yields_a_different_dll() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let copy = temp_root("copy");
        std::fs::create_dir_all(&copy).expect("temp root");
        std::fs::copy(root.root().join("FFXiMain.dll"), copy.join("FFXiMain.dll"))
            .expect("copy FFXiMain.dll");

        let mut calib = MapCalibration::default();
        let first = calib.ensure_dll(root.root()).expect("FFXiMain.dll loads");
        let same = calib.ensure_dll(root.root()).expect("FFXiMain.dll loads");
        assert!(std::sync::Arc::ptr_eq(&first, &same), "same root, same dll");

        let swapped = calib.ensure_dll(&copy).expect("the copied dll loads");
        assert!(
            !std::sync::Arc::ptr_eq(&first, &swapped),
            "a root swap must re-read the table from the new install"
        );
        assert_eq!(
            swapped.zone_map_counts(),
            first.zone_map_counts(),
            "an identical dll under another root carries the same table"
        );
        let _ = std::fs::remove_dir_all(&copy);
    }
}
