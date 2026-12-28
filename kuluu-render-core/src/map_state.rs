//! Minimap state shared by the minimap bake, the Map screen and the world overlays.

use bevy::prelude::*;

pub const MINIMAP_TEX_SIZE: u32 = 256;

/// Render layer that the zone geometry carries for the top-down minimap bake (see `dat_mmb`).
pub const MINIMAP_BAKE_LAYER: usize = 3;

#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MinimapMode {
    #[default]
    Auto,
    TopDown,
    Retail,
}

/// The map DAT images draw a 15×15 grid, A–O by 1–15, in 32 px cells inside
/// a 16 px border of the 512 px picture (zone 230 map, file 5476). A cell is
/// therefore 1/16 of the map span and the grid starts half a cell in.
/// Paired clock labels confirm it (kuluu-next-ajou).
const MAP_GRID_CELL_PX: i32 = 32;
const MAP_GRID_BORDER_PX: i32 = MAP_GRID_CELL_PX / 2;
/// Pixels of the map sheet that a [`MinimapAabb`] spans.
pub const MAP_SHEET_PX: f32 = 512.0;
/// Keeps a position that computes to just under a whole pixel on that pixel despite float error.
const PIXEL_SLACK: f32 = 0.032;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MinimapAabb {
    pub min: Vec2,

    pub max: Vec2,
}

impl MinimapAabb {
    pub fn world_to_uv(&self, world: Vec3) -> Vec2 {
        let span = self.max - self.min;
        let safe = Vec2::new(
            if span.x.abs() < f32::EPSILON {
                1.0
            } else {
                span.x
            },
            if span.y.abs() < f32::EPSILON {
                1.0
            } else {
                span.y
            },
        );
        Vec2::new(
            ((world.x - self.min.x) / safe.x).clamp(0.0, 1.0),
            ((world.z - self.min.y) / safe.y).clamp(0.0, 1.0),
        )
    }

    pub fn world_to_uv_or_offscreen(&self, world: Vec3) -> Option<Vec2> {
        let span = self.max - self.min;
        if span.x.abs() < f32::EPSILON || span.y.abs() < f32::EPSILON {
            return None;
        }
        let u = (world.x - self.min.x) / span.x;
        let v = (world.z - self.min.y) / span.y;
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return None;
        }
        Some(Vec2::new(u, v))
    }

    /// Inverse of `world_to_uv` on the XZ plane: a UV in 0..1 back to world
    /// `(x, z)`. Height is not recoverable from a 2D map, so callers supply their
    /// own Y. Used to place map markers at the crosshair.
    pub fn uv_to_world(&self, uv: Vec2) -> Vec2 {
        let span = self.max - self.min;
        Vec2::new(self.min.x + uv.x * span.x, self.min.y + uv.y * span.y)
    }

    /// The grid cell of a world position. The reference rounds the position to a
    /// whole map sheet pixel before it picks the cell, east and north each
    /// truncated after adding a half
    /// (docs/wide-scan-dot-projection-implement-084c-w593-20261226.json), so a
    /// position within half a pixel of a line reads as the rounded side.
    ///
    /// The reference does not clamp: it divides the pixel past the border by the cell size toward
    /// zero, so a position off the sheet reads past O, past 15, or at 0 and below
    /// (docs/shadow-map-cell-light-fade-rules-static-read-implement-084c-w715-20261226.json,
    /// `map_cell`). The column is the byte `'A' + n` whatever n is, printed as one character
    /// (`FFXiMain.dll` 30261102_0 VA 0x101F8C10, `(%c-%d)`), so a position left of A reads `@`,
    /// then digits.
    pub fn world_to_grid(&self, world: Vec3) -> (char, i16) {
        let span = self.max - self.min;
        // `north_sign` turns world south (+z) into the axis the rounding runs on.
        let cell = |at: f32, min: f32, span: f32, north_sign: f32| {
            if span.abs() < f32::EPSILON {
                return 0;
            }
            let scale = MAP_SHEET_PX / span;
            let along = north_sign * at * scale;
            let rounding = north_sign * ((along + 0.5).trunc() - along - 0.5);
            let pixel = (at - min) * scale + rounding;
            let whole = (pixel + PIXEL_SLACK).floor() as i32;
            (whole - MAP_GRID_BORDER_PX) / MAP_GRID_CELL_PX
        };
        let east = cell(world.x, self.min.x, span.x, 1.0);
        let south = cell(world.z, self.min.y, span.y, -1.0);
        // `%c` takes the low byte.
        let column = (i32::from(b'A') + east) as u8;
        (char::from(column), (south + 1) as i16)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum RetailStatus {
    #[default]
    Idle,
    Loaded,
    Failed(String),
}

#[derive(Resource, Default)]
pub struct MinimapState {
    /// Resolved zone-DAT file id the current top-down bake mirrors (the Mog House
    /// interior and the surrounding city share a zone_id but not a file id).
    pub baked_file_id: Option<u32>,

    /// Quantized time-of-day lighting the current top-down bake was rendered
    /// under; a change re-bakes so the lit map tracks Vana'diel time.
    pub baked_lighting_bucket: Option<u64>,

    pub topdown_image: Option<Handle<Image>>,

    pub aabb: Option<MinimapAabb>,

    pub retail_image: Option<Handle<Image>>,

    pub retail_aabb: Option<MinimapAabb>,

    pub retail_zone: Option<u16>,

    pub retail_status: RetailStatus,

    pub retail_failed_zones: std::collections::HashSet<u16>,
}

impl MinimapState {
    pub fn clear_for_logout(&mut self) {
        *self = Self::default();
    }

    pub fn resolved_mode(&self, mode: MinimapMode) -> MinimapMode {
        match mode {
            MinimapMode::Auto => {
                if self.retail_image.is_some() {
                    MinimapMode::Retail
                } else {
                    MinimapMode::TopDown
                }
            }
            explicit => explicit,
        }
    }

    pub fn active_aabb(&self, mode: MinimapMode) -> Option<MinimapAabb> {
        match self.resolved_mode(mode) {
            MinimapMode::Retail => self.retail_aabb,
            MinimapMode::TopDown => self.aabb,
            MinimapMode::Auto => unreachable!("resolved_mode never returns Auto"),
        }
    }

    pub fn active_image(&self, mode: MinimapMode) -> Handle<Image> {
        match self.resolved_mode(mode) {
            MinimapMode::Retail => self.retail_image.clone(),
            MinimapMode::TopDown => self.topdown_image.clone(),
            MinimapMode::Auto => unreachable!("resolved_mode never returns Auto"),
        }
        .unwrap_or(bevy::image::TRANSPARENT_IMAGE_HANDLE)
    }
}

/// The map number of the zone collision object under the player's feet, 0 when
/// nothing was hit. The zone collision owner writes it in
/// [`SelfFloorMapNumberSet`]; the zone-map selection reads it after that set.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SelfFloorMapNumber(pub u8);

/// The map number under each loaded party and alliance member, by server id, read as
/// [`SelfFloorMapNumber`] is.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct MemberFloorMapNumbers(pub std::collections::HashMap<u32, u8>);

/// Member positions the server reported for the open Full Map (s2c 0x0A0), in Bevy
/// coordinates, by member id. The map plugin writes it; [`SelfFloorMapNumberSet`] reads it to
/// give a member without an actor a map number.
#[derive(Resource, Debug, Default)]
pub struct ServerMemberPositions(pub std::collections::HashMap<u32, Vec3>);

/// The systems that write [`SelfFloorMapNumber`] and [`MemberFloorMapNumbers`].
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct SelfFloorMapNumberSet;
