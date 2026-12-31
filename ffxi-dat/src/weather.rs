use std::collections::HashMap;

use crate::{
    chunk::{self, ChunkNode},
    kind::ChunkKind,
    mmb::D3DCOLOR_CHANNEL_MASK,
    mzb::AreaResourceId,
    DatError, DatRoot, Result,
};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WeatherRecord {
    pub time_minutes: u32,

    // research/xim EnvironmentSection.kt indoorFlag@0 (==1 => indoors).
    pub indoors: bool,

    /// Both the sun and the moon light come from straight above at every hour. Only
    /// [`Self::without_weather`] sets it.
    pub overhead_light: bool,

    pub sunlight_diffuse_entity: [f32; 4],
    pub moonlight_diffuse_entity: [f32; 4],
    /// The entity light bytes as stored, for generator op 0x90.
    pub environment_light: EnvironmentLight,
    // research/xim EnvironmentSection.kt getDirectionOfIndoorDiffuseLight:
    // when indoors, the block's moonLightColor bytes are not a color but a SIGNED
    // to-light direction (byte as i8 / 128, normalized, negated), and the single
    // static indoor DiffuseLight replaces the sun/moon arc. FFXI (Y-down) space.
    pub indoor_light_dir_entity: [f32; 3],
    pub ambient_entity: [f32; 4],
    pub fog_entity: [f32; 4],
    pub max_fog_dist_entity: f32,
    pub min_fog_dist_entity: f32,
    // research/xim EnvironmentSection.kt read LightConfig.diffuseMultiplier (model block @36).
    pub diffuse_mul_entity: f32,

    pub sunlight_diffuse_landscape: [f32; 4],
    pub moonlight_diffuse_landscape: [f32; 4],
    pub indoor_light_dir_landscape: [f32; 3],
    /// Direction toward the zone's indoor light, for terrain that takes it on top of the area's
    /// own light. [`Self::moonlight_diffuse_landscape`] then holds its colour. Only
    /// [`sample_zone_lit_area`] sets it.
    pub zone_light_dir_landscape: Option<[f32; 3]>,
    pub ambient_landscape: [f32; 4],
    pub fog_landscape: [f32; 4],
    pub max_fog_dist_landscape: f32,
    pub min_fog_dist_landscape: f32,
    // research/xim EnvironmentSection.kt read LightConfig.diffuseMultiplier (terrain block @68).
    pub diffuse_mul_landscape: f32,

    pub fog_offset: f32,
    pub max_far_clip: f32,

    /// Gradient band count of the sky. The sky is drawn only above [`SKY_BANDS_UNDRAWN_MAX`]
    /// (docs/weather-record-ambient-drawlog-observations-20261216.json).
    pub sky_bands: u8,

    /// The backdrop of a record that draws no sky. A record that draws one shows its first sky
    /// ring instead (docs/charts/world-render-indoor-sky.md#indoor-background-colour).
    pub background_color: [f32; 4],

    pub skybox_colors: [[f32; 4]; 8],

    pub skybox_altitudes: [f32; 8],

    /// The colours as the file stores them. [`sample_weather_at`] blends these and decodes the
    /// result. A record built without them blends its decoded colours.
    pub stored: Option<StoredColours>,
}

/// The colour bytes of a weather record, red first.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StoredColours {
    pub sun_entity: [u8; 4],
    pub moon_entity: [u8; 4],
    pub ambient_entity: [u8; 4],
    pub fog_entity: [u8; 4],
    pub sun_landscape: [u8; 4],
    pub moon_landscape: [u8; 4],
    pub ambient_landscape: [u8; 4],
    pub fog_landscape: [u8; 4],
    pub background: [u8; 4],
    pub skybox: [[u8; 4]; 8],
}

impl StoredColours {
    /// Reads the colours from a body of at least [`WEATHER_DATA_SIZE`] bytes.
    fn from_body(body: &[u8]) -> Self {
        let at = |off: usize| std::array::from_fn(|i| body[off + i]);
        Self {
            sun_entity: at(12),
            moon_entity: at(16),
            ambient_entity: at(20),
            fog_entity: at(24),
            sun_landscape: at(44),
            moon_landscape: at(48),
            ambient_landscape: at(52),
            fog_landscape: at(56),
            background: at(76),
            skybox: std::array::from_fn(|i| at(108 + 4 * i)),
        }
    }

    /// Moves each byte by `t` of the way to `other` and drops the fraction of the step, so a
    /// blended colour changes in whole bytes
    /// (docs/zhayolm-dusk-ring-blend-live-implement-3471-w183-20261221.json).
    fn blend(&self, other: &Self, t: f32) -> Self {
        let mix = |a: [u8; 4], b: [u8; 4]| std::array::from_fn(|i| blend_byte(a[i], b[i], t));
        Self {
            sun_entity: mix(self.sun_entity, other.sun_entity),
            moon_entity: mix(self.moon_entity, other.moon_entity),
            ambient_entity: mix(self.ambient_entity, other.ambient_entity),
            fog_entity: mix(self.fog_entity, other.fog_entity),
            sun_landscape: mix(self.sun_landscape, other.sun_landscape),
            moon_landscape: mix(self.moon_landscape, other.moon_landscape),
            ambient_landscape: mix(self.ambient_landscape, other.ambient_landscape),
            fog_landscape: mix(self.fog_landscape, other.fog_landscape),
            background: mix(self.background, other.background),
            skybox: std::array::from_fn(|i| mix(self.skybox[i], other.skybox[i])),
        }
    }
}

impl WeatherRecord {
    /// The record the reference uses where no weather directory matches: grey light from
    /// straight above, grey fog from 80 to 100, no sky and a black backdrop
    /// (docs/charts/world-render-weather-change.md#no-weather-directory).
    pub fn without_weather() -> Self {
        const GREY: [u8; 4] = [0x80; 4];
        const FOG_START: f32 = 80.0;
        const FOG_END: f32 = 100.0;
        const FOG_OFFSET: f32 = 80.0;
        const FAR_CLIP: f32 = 100.0;
        let mut record = Self {
            overhead_light: true,
            max_fog_dist_entity: FOG_END,
            min_fog_dist_entity: FOG_START,
            diffuse_mul_entity: 1.0,
            max_fog_dist_landscape: FOG_END,
            min_fog_dist_landscape: FOG_START,
            diffuse_mul_landscape: 1.0,
            fog_offset: FOG_OFFSET,
            max_far_clip: FAR_CLIP,
            ..Self::default()
        };
        record.decode_colours(StoredColours {
            sun_entity: GREY,
            moon_entity: GREY,
            ambient_entity: GREY,
            fog_entity: GREY,
            sun_landscape: GREY,
            moon_landscape: GREY,
            ambient_landscape: GREY,
            fog_landscape: GREY,
            ..StoredColours::default()
        });
        record
    }

    /// This untinted area record under the indoor light of `zone`: the zone's ambient and fog
    /// replace the area's, and the zone's terrain light joins the area's own. The area's
    /// multipliers scale the zone's colours.
    fn lit_by_zone(mut self, zone: &Self, sun: ZoneLitActorSun) -> Self {
        let rescaled = |[r, g, b, a]: [f32; 4], from: f32, to: f32| {
            let scale = if from > 0.0 { to / from } else { 0.0 };
            [r * scale, g * scale, b * scale, a]
        };
        self.zone_light_dir_landscape = Some(zone.indoor_light_dir_landscape);
        self.moonlight_diffuse_landscape = rescaled(
            zone.sunlight_diffuse_landscape,
            zone.diffuse_mul_landscape,
            self.diffuse_mul_landscape,
        );
        if sun == ZoneLitActorSun::Zone {
            self.sunlight_diffuse_entity = rescaled(
                zone.sunlight_diffuse_entity,
                zone.diffuse_mul_entity,
                self.diffuse_mul_entity,
            );
            self.environment_light.sun = zone.environment_light.sun;
        }
        self.environment_light.ambient = zone.environment_light.ambient;
        self.ambient_entity = zone.ambient_entity;
        self.fog_entity = zone.fog_entity;
        self.max_fog_dist_entity = zone.max_fog_dist_entity;
        self.min_fog_dist_entity = zone.min_fog_dist_entity;
        self.ambient_landscape = zone.ambient_landscape;
        self.fog_landscape = zone.fog_landscape;
        self.max_fog_dist_landscape = zone.max_fog_dist_landscape;
        self.min_fog_dist_landscape = zone.min_fog_dist_landscape;
        self.stored = None;
        self
    }

    /// Whether the reference draws the sky for this record.
    pub fn draws_sky(&self) -> bool {
        self.sky_bands > SKY_BANDS_UNDRAWN_MAX
    }

    /// Sets every colour field from stored bytes and this record's diffuse multipliers.
    fn decode_colours(&mut self, stored: StoredColours) {
        let word = u32::from_le_bytes;
        let rgb = |c: [u8; 4]| std::array::from_fn(|i| f32::from(c[i]) / 255.0);
        let (entity, landscape) = (self.diffuse_mul_entity, self.diffuse_mul_landscape);
        self.sunlight_diffuse_entity = diffuse_to_color(word(stored.sun_entity), entity);
        self.moonlight_diffuse_entity = diffuse_to_color(word(stored.moon_entity), entity);
        self.environment_light = EnvironmentLight {
            sun: rgb(stored.sun_entity),
            moon: rgb(stored.moon_entity),
            ambient: rgb(stored.ambient_entity),
        };
        self.ambient_entity = ambient_to_color(word(stored.ambient_entity));
        self.fog_entity = u32_to_rgba(word(stored.fog_entity));
        self.sunlight_diffuse_landscape = diffuse_to_color(word(stored.sun_landscape), landscape);
        self.moonlight_diffuse_landscape = diffuse_to_color(word(stored.moon_landscape), landscape);
        self.ambient_landscape = ambient_to_color(word(stored.ambient_landscape));
        self.fog_landscape = u32_to_rgba(word(stored.fog_landscape));
        self.background_color = u32_to_rgba(word(stored.background));
        self.skybox_colors = stored.skybox.map(|c| u32_to_rgba(word(c)));
        self.stored = Some(stored);
    }
}

#[derive(Debug, thiserror::Error)]
pub enum WeatherError {
    #[error("Weather chunk too small: need at least {needed} bytes for WeatherData, got {actual}")]
    TooSmall { needed: usize, actual: usize },
    #[error("Weather chunk name {0:?} is not a valid HHMM time string")]
    BadTimeName([u8; 4]),
}

impl From<WeatherError> for DatError {
    fn from(e: WeatherError) -> Self {
        DatError::Weather(format!("{e}"))
    }
}

pub const WEATHER_DATA_SIZE: usize = 176;

/// The largest band count at which the reference draws no sky.
pub const SKY_BANDS_UNDRAWN_MAX: u8 = 2;

/// The entity sunlight, moonlight and ambient colours of a weather record as raw bytes / 255,
/// without the diffuse multiplier or ambient bias. Generator op 0x90 lights an element with
/// them when it is created (docs/particle-environment-light-op90-observations-20261129.json).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct EnvironmentLight {
    pub sun: [f32; 3],
    pub moon: [f32; 3],
    pub ambient: [f32; 3],
}

impl EnvironmentLight {
    /// The per-channel factor op 0x90 multiplies the element colour by: sun plus ambient, or
    /// moon plus ambient when that sum is brighter (by its squared length) and the record is
    /// not indoors.
    pub fn term(&self, indoors: bool) -> [f32; 3] {
        let sum =
            |light: [f32; 3]| std::array::from_fn::<f32, 3, _>(|i| light[i] + self.ambient[i]);
        let (day, night) = (sum(self.sun), sum(self.moon));
        let power = |c: [f32; 3]| c.iter().map(|v| v * v).sum::<f32>();
        if !indoors && power(night) > power(day) {
            night
        } else {
            day
        }
    }

    fn lerp(&self, other: &Self, t: f32) -> Self {
        let mix = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
        Self {
            sun: mix(self.sun, other.sun),
            moon: mix(self.moon, other.moon),
            ambient: mix(self.ambient, other.ambient),
        }
    }
}

pub fn parse_weather_record(name: &[u8; 4], body: &[u8]) -> Result<WeatherRecord> {
    if body.len() < WEATHER_DATA_SIZE {
        return Err(WeatherError::TooSmall {
            needed: WEATHER_DATA_SIZE,
            actual: body.len(),
        }
        .into());
    }
    let time_minutes = parse_time_name(name)?;

    let u32_at =
        |off: usize| u32::from_le_bytes([body[off], body[off + 1], body[off + 2], body[off + 3]]);
    let f32_at =
        |off: usize| f32::from_le_bytes([body[off], body[off + 1], body[off + 2], body[off + 3]]);

    let mut record = WeatherRecord {
        time_minutes,
        indoors: u32_at(0) == 1,
        indoor_light_dir_entity: indoor_light_direction(u32_at(16)),
        max_fog_dist_entity: f32_at(28),
        min_fog_dist_entity: f32_at(32),
        diffuse_mul_entity: f32_at(36),
        indoor_light_dir_landscape: indoor_light_direction(u32_at(48)),
        max_fog_dist_landscape: f32_at(60),
        min_fog_dist_landscape: f32_at(64),
        diffuse_mul_landscape: f32_at(68),
        fog_offset: f32_at(80),
        max_far_clip: f32_at(88),
        sky_bands: body[94],
        skybox_altitudes: std::array::from_fn(|i| f32_at(140 + 4 * i)),
        ..WeatherRecord::default()
    };
    record.decode_colours(StoredColours::from_body(body));
    Ok(record)
}

fn u32_to_rgba(c: u32) -> [f32; 4] {
    let r = (c & D3DCOLOR_CHANNEL_MASK) as f32 / 255.0;
    let g = ((c >> 8) & D3DCOLOR_CHANNEL_MASK) as f32 / 255.0;
    let b = ((c >> 16) & D3DCOLOR_CHANNEL_MASK) as f32 / 255.0;
    let a = ((c >> 24) & D3DCOLOR_CHANNEL_MASK) as f32 / 128.0;
    [r, g, b, a]
}

// research/xim EnvironmentSection.kt EnvironmentLighting biasThreshold,184-204.
// The ambient decode still applies this tint to each keyframe.
const COLOR_BIAS: [f32; 3] = [1.4, 1.36, 1.45];
const BIAS_THRESHOLD_BYTE: u32 = 0xCC;

/// Tint for a directional light whose channels are all below
/// [`DIFFUSE_TINT_THRESHOLD`]. These values are live reads from the October
/// reference build.
pub const DIFFUSE_TINT: [f32; 3] = [1.3917, 1.3606, 1.4529];
/// Strict upper bound that every diffuse channel must be under for the tint.
pub const DIFFUSE_TINT_THRESHOLD: f32 = 0.8;

/// Decodes a weather diffuse color as `byte / 255 * mul` per RGB channel.
///
/// The result is untinted and can exceed 1.0. [`sample_weather`] applies
/// [`tint_diffuse_light`] after it interpolates the keyframes.
pub fn diffuse_to_color(byte_rgba: u32, mul: f32) -> [f32; 4] {
    let r = (byte_rgba & D3DCOLOR_CHANNEL_MASK) as f32 / 255.0 * mul;
    let g = ((byte_rgba >> 8) & D3DCOLOR_CHANNEL_MASK) as f32 / 255.0 * mul;
    let b = ((byte_rgba >> 16) & D3DCOLOR_CHANNEL_MASK) as f32 / 255.0 * mul;
    let a = ((byte_rgba >> 24) & D3DCOLOR_CHANNEL_MASK) as f32 / 128.0;
    [r, g, b, a]
}

/// Forms the directional light color from an interpolated, multiplied diffuse.
///
/// When every RGB channel is strictly below [`DIFFUSE_TINT_THRESHOLD`], each
/// channel is multiplied by [`DIFFUSE_TINT`] and then clamped to 1.0.
/// Otherwise the light is returned unchanged, including channels above 1.0.
/// Alpha always passes through unchanged.
///
/// The reference applies this rule to each directional light as it is set, so
/// the threshold tests the per-frame value and not the keyframes. An untinted
/// light can stay overbright; fixed-function lighting saturates the lit vertex
/// colour, not the light.
pub fn tint_diffuse_light(diffuse: [f32; 4]) -> [f32; 4] {
    let [r, g, b, a] = diffuse;
    if r < DIFFUSE_TINT_THRESHOLD && g < DIFFUSE_TINT_THRESHOLD && b < DIFFUSE_TINT_THRESHOLD {
        [
            (r * DIFFUSE_TINT[0]).min(1.0),
            (g * DIFFUSE_TINT[1]).min(1.0),
            (b * DIFFUSE_TINT[2]).min(1.0),
            a,
        ]
    } else {
        diffuse
    }
}

// research/xim EnvironmentSection.kt ambientToColor: bias iff every RAW
// byte < 0xCC, channel = bias*byte/510, then upper-ceiling 0.5 (Color.clamp(0.5)
// == coerceIn(0,0.5), a max not a min).
pub fn ambient_to_color(byte_rgba: u32) -> [f32; 4] {
    let rb = byte_rgba & D3DCOLOR_CHANNEL_MASK;
    let gb = (byte_rgba >> 8) & D3DCOLOR_CHANNEL_MASK;
    let bb = (byte_rgba >> 16) & D3DCOLOR_CHANNEL_MASK;
    let ab = (byte_rgba >> 24) & D3DCOLOR_CHANNEL_MASK;

    let bias = if rb < BIAS_THRESHOLD_BYTE && gb < BIAS_THRESHOLD_BYTE && bb < BIAS_THRESHOLD_BYTE {
        COLOR_BIAS
    } else {
        [1.0, 1.0, 1.0]
    };

    let r = (bias[0] * rb as f32 / 510.0).min(0.5);
    let g = (bias[1] * gb as f32 / 510.0).min(0.5);
    let b = (bias[2] * bb as f32 / 510.0).min(0.5);
    let a = (ab as f32 / 128.0).min(0.5);
    [r, g, b, a]
}

// research/xim EnvironmentSection.kt getDirectionOfIndoorDiffuseLight: signed bytes / 128, normalized,
// negated. Degenerate (all-zero) input yields the zero vector; consumers treat a
// zero direction as "no indoor diffuse light".
pub fn indoor_light_direction(byte_rgba: u32) -> [f32; 3] {
    let x = (byte_rgba & D3DCOLOR_CHANNEL_MASK) as u8 as i8 as f32 / 128.0;
    let y = ((byte_rgba >> 8) & D3DCOLOR_CHANNEL_MASK) as u8 as i8 as f32 / 128.0;
    let z = ((byte_rgba >> 16) & D3DCOLOR_CHANNEL_MASK) as u8 as i8 as f32 / 128.0;
    let len = (x * x + y * y + z * z).sqrt();
    if len <= f32::EPSILON {
        return [0.0, 0.0, 0.0];
    }
    [-x / len, -y / len, -z / len]
}

fn parse_time_name(name: &[u8; 4]) -> Result<u32> {
    let mut acc = 0u32;
    for &b in name {
        if !b.is_ascii_digit() {
            return Err(WeatherError::BadTimeName(*name).into());
        }
        acc = acc * 10 + (b - b'0') as u32;
    }
    let hh = acc / 100;
    let mm = acc % 100;
    if hh >= 24 || mm >= 60 {
        return Err(WeatherError::BadTimeName(*name).into());
    }
    Ok(hh * 60 + mm)
}

pub fn collect_weather_records(dat_bytes: &[u8]) -> Vec<WeatherRecord> {
    let mut out: Vec<WeatherRecord> = Vec::new();
    for c in chunk::walk(dat_bytes).filter_map(std::result::Result::ok) {
        if ChunkKind::from_u8(c.kind) != Some(ChunkKind::Weather) {
            continue;
        }
        if let Ok(r) = parse_weather_record(&c.name, c.data) {
            out.push(r);
        }
    }

    out.retain(|r| {
        !r.skybox_colors
            .iter()
            .all(|c| c[0] == 0.0 && c[1] == 0.0 && c[2] == 0.0)
    });
    out.sort_by_key(|r| r.time_minutes);

    out.dedup_by_key(|r| r.time_minutes);
    out
}

pub type WeatherTypeId = [u8; 4];

// Retail indexes this table with the raw server weather number and does not
// bounds-check it: research/XIClient/src/XIClient/source/World/Weather/
// WeatherCondition.cpp (`WeatherTable1`), read by XiZone.cpp XiZone::GetWeatherResourceID
// `GetWeatherResourceID`. Rows are transcribed in DAT byte order; XIClient
// writes them as reversed multi-char int literals ('enif' == b"fine").
// The LSB id ordering (vendor/server/data/enums/weather.yaml Weather, None=0 ..
// Darkness=19) lines up 1:1 with the table index, so row 0 is `fine` — retail
// has no `None` special case. Do NOT source these from
// WeatherCondition.cpp's sibling `WeatherKeyframeLibrary.cpp`: that array is a
// FourCC-keyed load list, is compacted before use, and its row 7 literal is a
// typo (`sqal`, which no shipped directory uses).
const WEATHER_TYPE_IDS: [WeatherTypeId; 20] = [
    *b"fine", // 0  None
    *b"suny", // 1  Sunshine
    *b"clod", // 2  Clouds
    *b"mist", // 3  Fog
    *b"dryw", // 4  HotSpell
    *b"heat", // 5  HeatWave
    *b"rain", // 6  Rain
    *b"squl", // 7  Squall
    *b"dust", // 8  DustStorm
    *b"sand", // 9  SandStorm
    *b"wind", // 10 Wind
    *b"stom", // 11 Gales
    *b"snow", // 12 Snow
    *b"bliz", // 13 Blizzards
    *b"thdr", // 14 Thunder
    *b"bolt", // 15 Thunderstorms
    *b"aura", // 16 Auroras
    *b"ligt", // 17 StellarGlare
    *b"fogd", // 18 Gloom
    *b"dark", // 19 Darkness
];

// FFXiMain.dll 30261102_0 holds a second table of `1`-suffixed names at VA 0x10378CD0, in the
// order of the first. Scheduler stage 0xAE picks the table the zone draws (handler VA 0x1005D01F,
// setter VA 0x1018D0B0). Zones 58, 59 and 73-77 ship the suffixed sets.
const SUFFIXED_WEATHER_TYPE_IDS: [WeatherTypeId; 20] = [
    *b"fin1", *b"sun1", *b"clo1", *b"mis1", *b"dry1", *b"hea1", *b"rai1", *b"squ1", *b"dus1",
    *b"san1", *b"win1", *b"sto1", *b"sno1", *b"bli1", *b"thd1", *b"bol1", *b"aur1", *b"lig1",
    *b"fog1", *b"dar1",
];

/// The tag of the same weather in the suffixed table or in the plain one. A tag that neither
/// table holds is returned as it is.
pub fn weather_table_tag(tag: WeatherTypeId, suffixed: bool) -> WeatherTypeId {
    let table = if suffixed {
        &SUFFIXED_WEATHER_TYPE_IDS
    } else {
        &WEATHER_TYPE_IDS
    };
    weather_number(tag).map_or(tag, |number| table[usize::from(number)])
}

pub const WEATHER_TYPE_FALLBACK: WeatherTypeId = *b"suny";

// Find the `weat/<type>` directory node for the requested weather type anywhere in
// the zone dir tree (it lives under the zone root dir, e.g. f_ro/weat/clod).
//
// Most zones author only a handful of the 20 weather containers — `rain` ships in
// 16 zones against `suny`'s 130 — so an exact-match-or-nothing lookup leaves the
// sky bare for every weather the zone does not carry. Retail searches the
// container for the requested tag and falls back to `suny` on a miss
// (research/XIClient/src/XIClient/source/World/Weather/WeatherTransition.cpp WeatherTransition::WeatherTransition),
// which is the same single hop the 0x2F record selection takes.
pub fn find_weat_type<'a>(
    node: &'a ChunkNode<'a>,
    want: WeatherTypeId,
) -> Option<&'a ChunkNode<'a>> {
    find_weat_set(node, want).map(|set| set.dir)
}

/// Finds the `weat/<type>` set for `want` with the same `suny` fallback as
/// [`find_weat_type`], together with the `weat` container that holds it.
pub fn find_weat_set<'a>(node: &'a ChunkNode<'a>, want: WeatherTypeId) -> Option<WeatSet<'a>> {
    find_weat_set_exact(node, want).or_else(|| {
        (want != WEATHER_TYPE_FALLBACK)
            .then(|| find_weat_set_exact(node, WEATHER_TYPE_FALLBACK))
            .flatten()
    })
}

fn find_weat_set_exact<'a>(node: &'a ChunkNode<'a>, want: WeatherTypeId) -> Option<WeatSet<'a>> {
    for child in &node.children {
        if child.chunk.kind != ChunkKind::Rmp as u8 {
            continue;
        }
        if child.chunk.name == *b"weat" {
            for type_node in &child.children {
                if type_node.chunk.kind == ChunkKind::Rmp as u8 && type_node.chunk.name == want {
                    return Some(WeatSet {
                        weat: child,
                        dir: type_node,
                    });
                }
            }
        }
        if let Some(found) = find_weat_set_exact(child, want) {
            return Some(found);
        }
    }
    None
}

/// One `weat/<type>` weather set and the `weat` container it belongs to.
///
/// The reference binds a set's textures and meshes by name across the whole `weat`
/// container. The first chunk in file order with that name wins, even when it lies in
/// another weather's directory. At Selbina (file 348) the `fine` cloud mesh names
/// `fine_a01`, and the reference binds the DXT3 `dryw/fine` texture rather than
/// `fine/fine`. The `fine` sun generator draws the `suny/suns` mesh rather than `fine/suns`.
///
/// Generators and keyframe tracks still come from [`WeatSet::dir`]. No observation yet
/// shows them resolving across weathers.
#[derive(Debug, Clone, Copy)]
pub struct WeatSet<'a> {
    /// The `weat` container that holds every weather set of the zone.
    pub weat: &'a ChunkNode<'a>,
    /// The active weather's `weat/<type>` directory.
    pub dir: &'a ChunkNode<'a>,
}

impl<'a> WeatSet<'a> {
    /// Every non-directory chunk of the `weat` container in file order.
    pub fn resources(&self) -> Vec<&'a ChunkNode<'a>> {
        fn walk<'a>(node: &'a ChunkNode<'a>, out: &mut Vec<&'a ChunkNode<'a>>) {
            for child in &node.children {
                if child.chunk.kind == ChunkKind::Rmp as u8 {
                    walk(child, out);
                } else {
                    out.push(child);
                }
            }
        }
        let mut out = Vec::new();
        walk(self.weat, &mut out);
        out
    }

    /// The first chunk of `kind` named `name` in the `weat` container.
    pub fn first_named(&self, kind: ChunkKind, name: [u8; 4]) -> Option<&'a ChunkNode<'a>> {
        self.resources()
            .into_iter()
            .find(|c| c.chunk.kind == kind as u8 && c.chunk.name == name)
    }

    /// The first `Img` chunk in the `weat` container whose internal texture name has the
    /// local token `name`.
    ///
    /// The namespace token is ignored: Selbina's `fine` mesh binds `dryw`'s `fine_a01`.
    pub fn first_texture(&self, name: &str) -> Option<&'a ChunkNode<'a>> {
        if name.is_empty() {
            return None;
        }
        self.resources().into_iter().find(|c| {
            c.chunk.kind == ChunkKind::Img as u8
                && crate::texture::extract_texture_name(c.chunk.data).as_deref() == Some(name)
        })
    }
}

// Map an LSB weather id (vendor/server/data/enums/weather.yaml ordering) onto the
// `weat/<type>` subdir DatId. wire::Weather shares this discriminant order, so the
// viewer passes `weather as u16` straight through.
/// The `weat/<type>` tag for a weather id we may not have received yet.
///
/// `None` means "the server has not told us", which is **not** weather id 0 —
/// id 0 is a real row (`fine`). Indexing the table with 0 as an unknown-marker
/// only looked right while the table collapsed ids 0 and 1 onto the same tag.
pub fn weather_type_id_or_default(lsb_weather_id: Option<u16>) -> WeatherTypeId {
    lsb_weather_id.map_or(WEATHER_TYPE_FALLBACK, weather_type_id)
}

pub fn weather_type_id(lsb_weather_id: u16) -> WeatherTypeId {
    *WEATHER_TYPE_IDS
        .get(lsb_weather_id as usize)
        .unwrap_or(&WEATHER_TYPE_FALLBACK)
}

/// The weather number whose tag in either table is `tag`, the inverse of [`weather_type_id`].
pub fn weather_number(tag: WeatherTypeId) -> Option<u16> {
    [WEATHER_TYPE_IDS, SUFFIXED_WEATHER_TYPE_IDS]
        .iter()
        .find_map(|table| table.iter().position(|&t| t == tag))
        .map(|index| index as u16)
}

/// One ambient bed keyed by the Vana'diel minute it takes over at.
///
/// research/XIClient/src/XIClient/source/World/Weather/WeatherTransition.cpp WeatherTransition::FindPrevSound
/// `FindPrevSound` — the 0x3D Seps nested under a `weat/<type>` container whose name
/// passes [`crate::sep::activate_time_minutes`] are the per-time-of-day zone ambience;
/// the ones that fail it are the payloads of the sibling sound generators, not beds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AmbientCue {
    pub time_minutes: u32,
    pub se_id: u32,
    pub loops: bool,
}

#[derive(Debug, Clone, Default)]
pub struct WeatherSet {
    pub outdoor: Vec<WeatherRecord>,
    pub indoor: Vec<WeatherRecord>,
    pub outdoor_ambient: Vec<AmbientCue>,
    pub indoor_ambient: Vec<AmbientCue>,
    /// Whether the weather container has an `indo` child, with or without beds.
    pub has_indoor_dir: bool,
}

impl WeatherSet {
    pub fn is_empty(&self) -> bool {
        self.outdoor.is_empty()
            && self.indoor.is_empty()
            && self.outdoor_ambient.is_empty()
            && self.indoor_ambient.is_empty()
    }

    /// The bed candidates for the zone's place code.
    ///
    /// The reference sound lookup (FFXiMain VA 0x10189CA0, game 30261102_0)
    /// splits the beds on the `indo` child of the weather container. A set place
    /// code admits only the beds inside `indo`, so an `indo` without beds gives
    /// silence. A clear code admits only the beds outside it. A container
    /// without `indo` admits its beds for either code.
    pub fn ambient(&self, place_code: bool) -> &[AmbientCue] {
        if place_code && self.has_indoor_dir {
            &self.indoor_ambient
        } else {
            &self.outdoor_ambient
        }
    }
}

/// The bed retail would be playing at `time_minutes`.
///
/// WeatherTransition.cpp WeatherTransition::FindPrevSound: the greatest activate time earlier than now, and when
/// nothing is earlier the LAST candidate enumerated — not the latest-keyed one, so `cues`
/// must stay in DAT order. Retail's `<` is on sub-minute tick times against a key whose
/// seconds are always zero (FileResource.cpp FileResource::GetActivateTime), so at whole-minute resolution the
/// key that just took over is `<=` rather than `<`.
pub fn select_ambient(cues: &[AmbientCue], time_minutes: u32) -> Option<&AmbientCue> {
    let now = time_minutes % 1440;
    cues.iter()
        .filter(|c| c.time_minutes <= now)
        .min_by_key(|c| now - c.time_minutes)
        .or_else(|| cues.last())
}

/// One area's environment: the per-weather-type record sets keyed by the
/// `weat/<type>` DatId subdirectory.
pub type WeatherSetsByType = HashMap<WeatherTypeId, WeatherSet>;

// research/xim EnvironmentManager.kt getAreaEnvironmentDirectories keys
// the per-weather environment sets by the weather DatId subdirectory under the
// zone root's `weat` directory; each carries its own per-hour 0x2F record set and
// an `indo` indoor variant. We mirror that grouping here instead of the flat
// sort+dedup collapse that loses the weather-type/indoor distinction.
#[derive(Debug, Clone, Default)]
pub struct ZoneWeatherSets {
    pub by_type: WeatherSetsByType,

    /// Per-area environments, keyed by the [`AreaResourceId`] the zone's MZB
    /// placements bind to (XiArea.cpp XiArea::XiArea: each area loads its own container,
    /// found in the zone container under its FourCC). Sibling directories of
    /// `weat` under the zone root — `ev01`, `ev02`, `subl` — hold the same
    /// `<type>/<hhmm>` record shape as `weat` itself, and are where retail gets
    /// the darker, sunless fog and diffuse lights it draws building interiors
    /// with (ZoneRenderer.cpp ZoneRenderer::RenderChunk2).
    pub by_area: HashMap<AreaResourceId, WeatherSetsByType>,
}

impl ZoneWeatherSets {
    pub fn is_empty(&self) -> bool {
        self.by_type.is_empty()
    }

    /// The environment retail draws with for `area`.
    ///
    /// XiArea.cpp XiArea::FindAreaByFourCCAndGetFog (`FindAreaByFourCCAndGetFog`, and the identical
    /// ambient/diffuse-light accessors): a zero FourCC uses the zone's own area,
    /// and so does a FourCC that matches no loaded area — `FindAreaByFourCC`
    /// returns the zone on a miss (XiArea.cpp XiArea::FindAreaByFourCC). Zones do ship
    /// placements naming an area with no container (`ent4`, `ex02`), so the
    /// miss path is load-bearing, not defensive.
    pub fn area_by_type(&self, area: AreaResourceId) -> &WeatherSetsByType {
        if area == 0 {
            return &self.by_type;
        }
        self.by_area.get(&area).unwrap_or(&self.by_type)
    }
}

const WEAT_DIR: WeatherTypeId = *b"weat";
const INDO_DIR: WeatherTypeId = *b"indo";
// CYySepRes.cpp CYySepRes::CheckFourCC false rejects any Sep whose parent container FourCC is 'rtxe', which is
// `extr` in DAT byte order.
const EXTR_DIR: WeatherTypeId = *b"extr";

pub fn collect_zone_weather_sets(dat_bytes: &[u8]) -> ZoneWeatherSets {
    let tree = chunk::walk_tree(dat_bytes);
    let mut by_type: WeatherSetsByType = HashMap::new();
    let mut by_area: HashMap<AreaResourceId, WeatherSetsByType> = HashMap::new();

    // The `weat` directory sits under the zone root dir (e.g. f_ro/weat), not at
    // the file's top level, so we search the whole dir tree for it.
    find_weat_dirs(&tree, &mut by_type, &mut by_area);

    sort_weather_sets(
        by_type
            .values_mut()
            .chain(by_area.values_mut().flat_map(|a| a.values_mut())),
    );

    ZoneWeatherSets { by_type, by_area }
}

/// The area environments an interior DAT ships. Its root dir holds no `weat` container, so each
/// dir under it (`ev10`) is an area in its own right, named as its placements name it.
pub fn collect_interior_area_sets(dat_bytes: &[u8]) -> HashMap<AreaResourceId, WeatherSetsByType> {
    let tree = chunk::walk_tree(dat_bytes);
    let dirs = |node: &ChunkNode| node.chunk.kind == ChunkKind::Rmp as u8;
    let mut by_area: HashMap<AreaResourceId, WeatherSetsByType> = HashMap::new();
    for root in tree.children.iter().filter(|c| dirs(c)) {
        for child in root.children.iter().filter(|c| dirs(c)) {
            let mut area: WeatherSetsByType = HashMap::new();
            harvest_weat_dir(child, &mut area, HarvestAmbient::No);
            area.retain(|_, set| !set.is_empty());
            if !area.is_empty() {
                by_area
                    .entry(crate::mzb::area_resource_id_from_dir_name(
                        &child.chunk.name,
                    ))
                    .or_default()
                    .extend(area);
            }
        }
    }
    sort_weather_sets(by_area.values_mut().flat_map(|a| a.values_mut()));
    by_area
}

fn sort_weather_sets<'a>(sets: impl Iterator<Item = &'a mut WeatherSet>) {
    for set in sets {
        set.outdoor.sort_by_key(|r| r.time_minutes);
        set.outdoor.dedup_by_key(|r| r.time_minutes);
        set.indoor.sort_by_key(|r| r.time_minutes);
        set.indoor.dedup_by_key(|r| r.time_minutes);
    }
}

fn find_weat_dirs(
    node: &ChunkNode,
    by_type: &mut WeatherSetsByType,
    by_area: &mut HashMap<AreaResourceId, WeatherSetsByType>,
) {
    // A dir holding `weat` is a zone root, so its *other* dir children are the
    // area containers retail resolves by FourCC (XiArea.cpp XiArea::XiArea). Keying off
    // the `weat` sibling instead of the record shape keeps `weat/suny` — itself
    // a dir of dirs of 0x2F records, via `indo`/`lf01` — from registering as an
    // area of its own.
    let is_zone_root = node
        .children
        .iter()
        .any(|c| c.chunk.kind == ChunkKind::Rmp as u8 && c.chunk.name == WEAT_DIR);

    for child in &node.children {
        if child.chunk.kind != ChunkKind::Rmp as u8 {
            continue;
        }
        if child.chunk.name == WEAT_DIR {
            harvest_weat_dir(child, by_type, HarvestAmbient::Yes);
            continue;
        }
        if is_zone_root {
            let mut area: WeatherSetsByType = HashMap::new();
            harvest_weat_dir(child, &mut area, HarvestAmbient::No);
            area.retain(|_, set| !set.is_empty());
            if !area.is_empty() {
                by_area
                    .entry(crate::mzb::area_resource_id_from_dir_name(
                        &child.chunk.name,
                    ))
                    .or_default()
                    .extend(area);
            }
        }
        find_weat_dirs(child, by_type, by_area);
    }
}

// Ambient beds are harvested only from a real `weat` container. The area-container arm
// of find_weat_dirs treats every dir beside `weat` as a weather-type parent, and a zone
// root's other subtrees ship Seps whose names are valid HHMM by coincidence
// (`f_tu/fser/0111` is a footstep, `f_tu/effe/ggwa/0000` a waterfall).
enum HarvestAmbient {
    Yes,
    No,
}

fn harvest_weat_dir(weat: &ChunkNode, by_type: &mut WeatherSetsByType, ambient: HarvestAmbient) {
    for type_node in &weat.children {
        if type_node.chunk.kind != ChunkKind::Rmp as u8 {
            continue;
        }
        let set = by_type.entry(type_node.chunk.name).or_default();
        push_weather_records(type_node, &mut set.outdoor);
        for child in &type_node.children {
            if child.chunk.kind == ChunkKind::Rmp as u8 && child.chunk.name == INDO_DIR {
                push_weather_records(child, &mut set.indoor);
                set.has_indoor_dir |= matches!(ambient, HarvestAmbient::Yes);
            }
        }
        if matches!(ambient, HarvestAmbient::Yes) {
            push_ambient_cues(type_node, type_node.chunk.name, set);
        }
    }
}

// WeatherTransition.cpp WeatherTransition::FindPrevSound enumerates Seps with `PrepareFromResource(.., Sep, 0, -1)`,
// which descends the whole container, so a bed nested below the weather tag is in scope.
// :450-455 then splits them on whether their immediate parent is the `indo` child, and
// CYySepRes.cpp CYySepRes::CheckFourCC drops anything parented by `extr` outright.
fn push_ambient_cues(node: &ChunkNode, parent: WeatherTypeId, set: &mut WeatherSet) {
    for child in &node.children {
        if child.chunk.kind == ChunkKind::Rmp as u8 || !child.children.is_empty() {
            push_ambient_cues(child, child.chunk.name, set);
            continue;
        }
        if ChunkKind::from_u8(child.chunk.kind) != Some(ChunkKind::Sep) || parent == EXTR_DIR {
            continue;
        }
        let Some(time_minutes) = crate::sep::activate_time_minutes(&child.chunk.name) else {
            continue;
        };
        let Ok(sep) = crate::sep::Sep::parse(child.chunk.name, child.chunk.data) else {
            continue;
        };
        let cue = AmbientCue {
            time_minutes,
            se_id: sep.se_id,
            loops: sep.loops(),
        };
        if parent == INDO_DIR {
            set.indoor_ambient.push(cue);
        } else {
            set.outdoor_ambient.push(cue);
        }
    }
}

fn push_weather_records(dir: &ChunkNode, out: &mut Vec<WeatherRecord>) {
    for child in &dir.children {
        if ChunkKind::from_u8(child.chunk.kind) != Some(ChunkKind::Weather) {
            continue;
        }
        if let Ok(r) = parse_weather_record(&child.chunk.name, child.chunk.data) {
            out.push(r);
        }
    }
}

// FFXiMain 30261102_0 (kuluu-next-fk50.168): keys are the record names as HHMM (0x10072180).
// The lower key is the latest at or before now (0x1018B400), the upper the earliest after now,
// wrapping (0x1018B6C0). The weight is (now - lower) / (upper - lower) at tick resolution, with
// the day added across midnight (0x1018B910). A lone key is used as is. Zone 291 light 0 matched
// this rule at 17 live points from 15:59 to 16:50.
/// Samples a weather keyframe set at `time_minutes` (0..1440, whole minutes).
///
/// Same as [`sample_weather_at`] with a whole-minute time.
pub fn sample_weather(records: &[WeatherRecord], time_minutes: u32) -> Option<WeatherRecord> {
    sample_weather_at(records, time_minutes as f32)
}

/// Samples a weather keyframe set at `time_minutes`, a time of day in minutes that may
/// carry a fraction.
///
/// The lower key is the one with the latest time at or before now. The upper key is the
/// next one, wrapping past midnight. The weight is linear in minutes over that span.
pub fn sample_weather_at(records: &[WeatherRecord], time_minutes: f32) -> Option<WeatherRecord> {
    interpolate_weather_at(records, time_minutes).map(with_tinted_diffuse)
}

/// Whose light colour an actor in [`crate::mzb::ZONE_LIT_AREA`] takes. The direction is the
/// area's in both cases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneLitActorSun {
    Area,
    Zone,
}

impl ZoneLitActorSun {
    /// The reference names these two maps in its code. Every other map uses the area's colour.
    const ZONE_COLOUR_MAPS: [u16; 2] = [132, 182];

    pub fn of_zone_file(file_id: Option<u32>) -> Self {
        let named = Self::ZONE_COLOUR_MAPS
            .iter()
            .any(|&map| file_id == Some(crate::zone_dat::scene_map_dat_file_id(map)));
        if named {
            Self::Zone
        } else {
            Self::Area
        }
    }
}

/// Samples `area`, the keyframes of [`crate::mzb::ZONE_LIT_AREA`], as [`sample_weather_at`] does.
///
/// Under an indoor `zone` record, the reference also gives this area the zone's terrain light,
/// ambient and fog (docs/charts/world-render-zone-lit-area.md). Without one, or for an area
/// record that is not indoor, the area keeps its own record.
pub fn sample_zone_lit_area(
    area: &[WeatherRecord],
    zone: &[WeatherRecord],
    time_minutes: f32,
    sun: ZoneLitActorSun,
) -> Option<WeatherRecord> {
    let own = interpolate_weather_at(area, time_minutes)?;
    let lit = match interpolate_weather_at(zone, time_minutes) {
        Some(zone) if own.indoors && zone.indoors => own.lit_by_zone(&zone, sun),
        _ => own,
    };
    Some(with_tinted_diffuse(lit))
}

/// [`sample_weather_at`] before the light tint.
fn interpolate_weather_at(records: &[WeatherRecord], time_minutes: f32) -> Option<WeatherRecord> {
    if records.len() <= 1 {
        return records.first().copied();
    }
    let now = time_minutes.rem_euclid(1440.0);
    let key = |r: &WeatherRecord| (r.time_minutes % 1440) as f32;
    // Minutes from `from` forward to `to`, in 0..1440.
    let ahead = |from: f32, to: f32| (to - from).rem_euclid(1440.0);

    let lower = records
        .iter()
        .min_by(|a, b| ahead(key(a), now).total_cmp(&ahead(key(b), now)))?;
    let upper = records
        .iter()
        .filter(|r| key(r) != key(lower))
        .min_by(|a, b| ahead(now, key(a)).total_cmp(&ahead(now, key(b))));
    let Some(upper) = upper else {
        return Some(*lower);
    };
    let span = ahead(key(lower), key(upper));
    let alpha = (ahead(key(lower), now) / span).clamp(0.0, 1.0);

    let mut blended = lerp_records(lower, upper, alpha, time_minutes.rem_euclid(1440.0) as u32);
    if let (Some(from), Some(to)) = (lower.stored, upper.stored) {
        blended.decode_colours(from.blend(&to, alpha));
    }
    Some(blended)
}

// Forms the per-frame sun and moon lights of both banks from the interpolated
// diffuse. Interpolating first matters: an interpolated light can fall below
// the tint threshold even when neither keyframe does.
fn with_tinted_diffuse(mut rec: WeatherRecord) -> WeatherRecord {
    rec.sunlight_diffuse_entity = tint_diffuse_light(rec.sunlight_diffuse_entity);
    rec.moonlight_diffuse_entity = tint_diffuse_light(rec.moonlight_diffuse_entity);
    rec.sunlight_diffuse_landscape = tint_diffuse_light(rec.sunlight_diffuse_landscape);
    rec.moonlight_diffuse_landscape = tint_diffuse_light(rec.moonlight_diffuse_landscape);
    rec
}

/// Blends two evaluated records field by field: `t` 0 is `a`, 1 is `b`.
///
/// Inputs are usually [`sample_weather`] results, which carry tinted diffuse
/// lights, and the blend does not re-tint them. Static fields (`indoors`, the
/// indoor light directions, `time_minutes`) come from `a`.
pub fn blend_weather_records(a: &WeatherRecord, b: &WeatherRecord, t: f32) -> WeatherRecord {
    lerp_records(a, b, t, a.time_minutes)
}

/// Moves `a` by `t` of the way to `b` and drops the fraction of the step, as a stored byte blends.
fn blend_byte(a: u8, b: u8, t: f32) -> u8 {
    let step = (f32::from(b) - f32::from(a)) * t;
    (i32::from(a) + step as i32).clamp(0, 255) as u8
}

fn lerp_records(a: &WeatherRecord, b: &WeatherRecord, t: f32, time_minutes: u32) -> WeatherRecord {
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    let lerp4 = |x: [f32; 4], y: [f32; 4]| {
        [
            lerp(x[0], y[0]),
            lerp(x[1], y[1]),
            lerp(x[2], y[2]),
            lerp(x[3], y[3]),
        ]
    };
    let mut sk_c = [[0.0; 4]; 8];
    let mut sk_a = [0.0; 8];
    for i in 0..8 {
        sk_c[i] = lerp4(a.skybox_colors[i], b.skybox_colors[i]);
        sk_a[i] = lerp(a.skybox_altitudes[i], b.skybox_altitudes[i]);
    }
    WeatherRecord {
        time_minutes,
        indoors: a.indoors,
        overhead_light: a.overhead_light,
        sunlight_diffuse_entity: lerp4(a.sunlight_diffuse_entity, b.sunlight_diffuse_entity),
        moonlight_diffuse_entity: lerp4(a.moonlight_diffuse_entity, b.moonlight_diffuse_entity),
        environment_light: a.environment_light.lerp(&b.environment_light, t),
        // Static per-zone direction, not a time-varying color: no interpolation.
        indoor_light_dir_entity: a.indoor_light_dir_entity,
        ambient_entity: lerp4(a.ambient_entity, b.ambient_entity),
        fog_entity: lerp4(a.fog_entity, b.fog_entity),
        max_fog_dist_entity: lerp(a.max_fog_dist_entity, b.max_fog_dist_entity),
        min_fog_dist_entity: lerp(a.min_fog_dist_entity, b.min_fog_dist_entity),
        diffuse_mul_entity: lerp(a.diffuse_mul_entity, b.diffuse_mul_entity),

        sunlight_diffuse_landscape: lerp4(
            a.sunlight_diffuse_landscape,
            b.sunlight_diffuse_landscape,
        ),
        moonlight_diffuse_landscape: lerp4(
            a.moonlight_diffuse_landscape,
            b.moonlight_diffuse_landscape,
        ),
        indoor_light_dir_landscape: a.indoor_light_dir_landscape,
        zone_light_dir_landscape: a.zone_light_dir_landscape,
        ambient_landscape: lerp4(a.ambient_landscape, b.ambient_landscape),
        fog_landscape: lerp4(a.fog_landscape, b.fog_landscape),
        max_fog_dist_landscape: lerp(a.max_fog_dist_landscape, b.max_fog_dist_landscape),
        min_fog_dist_landscape: lerp(a.min_fog_dist_landscape, b.min_fog_dist_landscape),
        diffuse_mul_landscape: lerp(a.diffuse_mul_landscape, b.diffuse_mul_landscape),

        fog_offset: lerp(a.fog_offset, b.fog_offset),
        max_far_clip: lerp(a.max_far_clip, b.max_far_clip),
        sky_bands: blend_byte(a.sky_bands, b.sky_bands, t),
        background_color: lerp4(a.background_color, b.background_color),
        skybox_colors: sk_c,
        skybox_altitudes: sk_a,
        stored: None,
    }
}

// FFXiMain.dll retail-2026-09 RVA 0xB84B0: byte lookup at head * 6480 + 3 * (day % 2160).
pub const FORECAST_DAYS: u32 = 2160;
pub const FORECAST_VALUES_PER_DAY: usize = 3;
pub const FORECAST_BYTES_PER_HEAD: usize = FORECAST_DAYS as usize * FORECAST_VALUES_PER_DAY;
pub const FORECAST_HEADS_LOW: usize = 100;
pub const FORECAST_HEADS_HIGH: usize = 200;

// research/XIClient/src/XIClient/source/Resource/Text/StringManager.cpp StringManager::Init.
pub const FORECAST_HEAD_LOW_FILE: u32 = 7032;
pub const FORECAST_DATA_LOW_FILE: u32 = 7033;
pub const FORECAST_HEAD_HIGH_FILE: u32 = 7036;
pub const FORECAST_DATA_HIGH_FILE: u32 = 7037;

/// The resident data bank selected when a forecast request begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForecastBank {
    Standard,
    Extended,
}

impl ForecastBank {
    pub fn for_region(region: u32) -> Self {
        if region < FORECAST_HEADS_LOW as u32 {
            Self::Standard
        } else {
            Self::Extended
        }
    }
}

#[derive(Debug, Clone)]
pub struct WeatherForecast {
    head_low: [u8; FORECAST_HEADS_LOW],
    data_low: Vec<u8>,
    head_high: [u8; FORECAST_HEADS_HIGH],
    data_high: Vec<u8>,
}

impl WeatherForecast {
    /// Assemble a table from its four parts. The host builds this from
    /// [`load_weather_forecast`]; tests build it directly with synthetic cells.
    pub fn from_parts(
        head_low: [u8; FORECAST_HEADS_LOW],
        data_low: Vec<u8>,
        head_high: [u8; FORECAST_HEADS_HIGH],
        data_high: Vec<u8>,
    ) -> Self {
        Self {
            head_low,
            data_low,
            head_high,
            data_high,
        }
    }

    /// Read three byte values using the region's own data bank.
    /// Invalid regions or truncated data return `None`.
    pub fn values(&self, region: u32, day: u32) -> Option<[u32; 3]> {
        self.values_from_bank(ForecastBank::for_region(region), region, day)
    }

    /// Report whether the host supplied any bytes for this bank.
    pub fn has_bank(&self, bank: ForecastBank) -> bool {
        !self.bank_data(bank).is_empty()
    }

    fn bank_data(&self, bank: ForecastBank) -> &[u8] {
        match bank {
            ForecastBank::Standard => &self.data_low,
            ForecastBank::Extended => &self.data_high,
        }
    }

    /// Resolve the consumer's region head against the previously requested data bank.
    /// The day wraps through the 2160-day cycle; invalid offsets return `None`.
    pub fn values_from_bank(&self, bank: ForecastBank, region: u32, day: u32) -> Option<[u32; 3]> {
        let day = (day % FORECAST_DAYS) as usize;
        let data = self.bank_data(bank);
        let head_table = if region < FORECAST_HEADS_LOW as u32 {
            &self.head_low[..]
        } else {
            &self.head_high[..]
        };
        let head_idx = (if region < FORECAST_HEADS_LOW as u32 {
            region
        } else {
            region - FORECAST_HEADS_LOW as u32
        }) as usize;
        let head = *head_table.get(head_idx)? as usize;
        let base = head * FORECAST_BYTES_PER_HEAD + FORECAST_VALUES_PER_DAY * day;
        if base + FORECAST_VALUES_PER_DAY > data.len() {
            return None;
        }
        Some(std::array::from_fn(|i| u32::from(data[base + i])))
    }
}

/// Load the forecast table from the install's four forecast DATs (7032/7033/
/// 7036/7037). The table is global — one copy serves every zone — so a host
/// loads it once and shares it across the event VMs it drives.
pub fn load_weather_forecast(root: &DatRoot) -> Result<WeatherForecast> {
    fn read_file(root: &DatRoot, file_id: u32) -> Result<Vec<u8>> {
        let loc = root.resolve(file_id)?;
        let path = loc.path_under(root);
        std::fs::read(&path).map_err(|e| DatError::Io {
            path: path.clone(),
            source: e,
        })
    }
    let head_low = read_file(root, FORECAST_HEAD_LOW_FILE)?;
    let head_high = read_file(root, FORECAST_HEAD_HIGH_FILE)?;
    if head_low.len() < FORECAST_HEADS_LOW || head_high.len() < FORECAST_HEADS_HIGH {
        return Err(DatError::Weather(format!(
            "forecast head tables too small: {FORECAST_HEAD_LOW_FILE}={} bytes (need {}), {FORECAST_HEAD_HIGH_FILE}={} bytes (need {})",
            head_low.len(),
            FORECAST_HEADS_LOW,
            head_high.len(),
            FORECAST_HEADS_HIGH
        )));
    }
    let data_low = read_file(root, FORECAST_DATA_LOW_FILE)?;
    let data_high = read_file(root, FORECAST_DATA_HIGH_FILE)?;

    Ok(WeatherForecast {
        head_low: head_low[..FORECAST_HEADS_LOW].try_into().unwrap(),
        data_low,
        head_high: head_high[..FORECAST_HEADS_HIGH].try_into().unwrap(),
        data_high,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_weather_tables_pair_their_tags_by_number() {
        assert_eq!(weather_table_tag(*b"suny", true), *b"sun1");
        assert_eq!(weather_table_tag(*b"sun1", false), *b"suny");
        assert_eq!(weather_table_tag(*b"dark", true), *b"dar1");
        assert_eq!(weather_number(*b"fin1"), Some(0));
        assert_eq!(weather_table_tag(*b"ev01", true), *b"ev01");
    }

    #[test]
    fn weather_number_inverts_the_tag_table() {
        assert_eq!(weather_number(*b"clod"), Some(2));
        assert_eq!(weather_number(*b"thdr"), Some(14));
        assert_eq!(weather_number(*b"dark"), Some(19));
        assert_eq!(weather_number(*b"zzzz"), None);
        for n in 0..WEATHER_TYPE_IDS.len() as u16 {
            assert_eq!(
                weather_type_id(weather_number(weather_type_id(n)).unwrap()),
                weather_type_id(n)
            );
        }
    }

    const CHUNK_HEADER_LEN: usize = 16;
    const CHUNK_UNIT: usize = 16;
    const DIR_KIND: u8 = 0x01;
    const DIR_END_KIND: u8 = 0x00;

    fn chunk(name: &[u8; 4], kind: u8, body: &[u8]) -> Vec<u8> {
        let total = CHUNK_HEADER_LEN + body.len();
        assert_eq!(total % CHUNK_UNIT, 0);
        let mut out = name.to_vec();
        out.extend_from_slice(
            &((kind as u32) | (((total / CHUNK_UNIT) as u32) << 7)).to_le_bytes(),
        );
        out.extend_from_slice(&[0u8; 8]);
        out.extend_from_slice(body);
        out
    }

    fn dir(name: &[u8; 4], children: Vec<u8>) -> Vec<u8> {
        let mut out = chunk(name, DIR_KIND, &[]);
        out.extend_from_slice(&children);
        out.extend_from_slice(&chunk(b"end ", DIR_END_KIND, &[]));
        out
    }

    fn weather_chunk(time: &[u8; 4], fog_r: u8) -> Vec<u8> {
        let mut body = [0u8; WEATHER_DATA_SIZE];
        body[56] = fog_r;
        chunk(time, ChunkKind::Weather as u8, &body)
    }

    fn zone_root_with_area() -> Vec<u8> {
        let zone_weat = dir(
            b"weat",
            dir(
                b"suny",
                [
                    weather_chunk(b"0000", 0x10),
                    dir(b"indo", weather_chunk(b"0000", 0x11)),
                ]
                .concat(),
            ),
        );
        let ev01 = dir(b"ev01", dir(b"suny", weather_chunk(b"0000", 0x20)));
        dir(b"t_sa", [zone_weat, ev01].concat())
    }

    #[test]
    fn area_container_beside_weat_becomes_its_own_environment() {
        let sets = collect_zone_weather_sets(&zone_root_with_area());
        let ev01 = crate::mzb::area_resource_id_from_dir_name(b"ev01");

        assert_eq!(
            sets.by_type[b"suny"].outdoor[0].fog_landscape[0],
            0x10 as f32 / 255.0
        );
        assert_eq!(
            sets.by_type[b"suny"].indoor[0].fog_landscape[0],
            0x11 as f32 / 255.0
        );
        assert_eq!(
            sets.by_area[&ev01][b"suny"].outdoor[0].fog_landscape[0],
            0x20 as f32 / 255.0
        );
    }

    // A 32-byte Img body: format flag, then the 8-byte namespace and 8-byte local tokens.
    fn img(chunk_name: &[u8; 4], namespace: &[u8; 8], local: &[u8; 8]) -> Vec<u8> {
        let mut body = [0u8; 32];
        body[0] = 0xA1;
        body[1..9].copy_from_slice(namespace);
        body[9..17].copy_from_slice(local);
        chunk(chunk_name, ChunkKind::Img as u8, &body)
    }

    fn mmb(name: &[u8; 4], marker: u8) -> Vec<u8> {
        chunk(name, ChunkKind::Mmb as u8, &[marker; 16])
    }

    // Selbina's layout: `dryw` precedes `fine`, both ship `cld_` and a `fine_a01` texture, and
    // `suns` first appears under `suny`, nested one level below the set's own copy.
    fn weat_with_shared_names() -> Vec<u8> {
        let suny = dir(b"suny", dir(b"lf01", mmb(b"suns", 1)));
        let dryw = dir(
            b"dryw",
            [img(b"fine", b"dryw    ", b"fine_a01"), mmb(b"cld_", 2)].concat(),
        );
        let fine = dir(
            b"fine",
            [
                img(b"fine", b"fine    ", b"fine_a01"),
                mmb(b"cld_", 3),
                mmb(b"suns", 4),
                img(b"only", b"fine    ", b"own_tex "),
            ]
            .concat(),
        );
        dir(b"t_se", dir(b"weat", [suny, dryw, fine].concat()))
    }

    #[test]
    fn weat_set_resources_resolve_first_in_file_across_the_container() {
        let bytes = weat_with_shared_names();
        let tree = chunk::walk_tree(&bytes);
        let set = find_weat_set(&tree, *b"fine").expect("fine ships");
        assert_eq!(set.dir.chunk.name, *b"fine");
        assert_eq!(set.weat.chunk.name, *b"weat");

        let tex = set.first_texture("fine_a01").expect("fine_a01");
        assert_eq!(
            crate::texture::extract_texture_tokens(tex.chunk.data).map(|(ns, _)| ns),
            Some("dryw".to_string()),
            "an earlier weather's texture wins regardless of namespace"
        );
        let mesh_marker = |name: [u8; 4]| {
            set.first_named(ChunkKind::Mmb, name)
                .map(|c| c.chunk.data[0])
        };
        assert_eq!(
            mesh_marker(*b"cld_"),
            Some(2),
            "dryw/cld_ precedes fine/cld_"
        );
        assert_eq!(
            mesh_marker(*b"suns"),
            Some(1),
            "nested suny/lf01/suns comes first"
        );
        assert!(
            set.first_texture("own_tex").is_some(),
            "a name only the set ships still resolves in the set"
        );
        assert!(set.first_texture("missing").is_none());
        assert!(set.first_texture("").is_none());
    }

    #[test]
    fn weat_set_falls_back_to_suny_inside_the_same_container() {
        let bytes = weat_with_shared_names();
        let tree = chunk::walk_tree(&bytes);
        let set = find_weat_set(&tree, *b"rain").expect("suny fallback");
        assert_eq!(set.dir.chunk.name, *b"suny");
        assert_eq!(
            find_weat_type(&tree, *b"rain").map(|d| d.chunk.name),
            Some(*b"suny")
        );
        let names: Vec<[u8; 4]> = set.resources().iter().map(|c| c.chunk.name).collect();
        assert_eq!(
            names,
            [*b"suns", *b"fine", *b"cld_", *b"fine", *b"cld_", *b"suns", *b"only"],
            "file order, directories omitted"
        );
    }

    #[test]
    fn weather_type_subdirs_do_not_register_as_areas() {
        // `weat/suny` is itself a directory of directories of 0x2F records (its
        // `indo` child), so only the `weat` sibling rule keeps it out of by_area.
        let sets = collect_zone_weather_sets(&zone_root_with_area());
        let suny = crate::mzb::area_resource_id_from_dir_name(b"suny");
        assert!(
            !sets.by_area.contains_key(&suny),
            "{:?}",
            sets.by_area.keys()
        );
        assert_eq!(sets.by_area.len(), 1);
    }

    #[test]
    fn unknown_and_zero_areas_fall_back_to_the_zone_environment() {
        // XiArea.cpp XiArea::FindAreaByFourCCAndGetFog: fourCC 0 short-circuits to the zone's own area, and
        // FindAreaByFourCC returns the zone on a miss — zones ship placements
        // naming areas with no container (`ent4`, `ex02`).
        let sets = collect_zone_weather_sets(&zone_root_with_area());
        let missing = crate::mzb::area_resource_id_from_dir_name(b"ent4");

        assert_eq!(
            sets.area_by_type(0)[b"suny"].outdoor[0].fog_landscape[0],
            0x10 as f32 / 255.0
        );
        assert_eq!(
            sets.area_by_type(missing)[b"suny"].outdoor[0].fog_landscape[0],
            0x10 as f32 / 255.0
        );
        assert_eq!(
            sets.area_by_type(crate::mzb::area_resource_id_from_dir_name(b"ev01"))[b"suny"].outdoor
                [0]
            .fog_landscape[0],
            0x20 as f32 / 255.0
        );
    }

    /// Southern San d'Oria: `t_sa/weat` plus the `ev01`/`ev02` interior areas its
    /// placements bind to. Pins the shipped layout the sibling rule reads, so a
    /// harvest that quietly stopped finding areas fails here and not only in a
    /// screenshot.
    // The reference's TEXTUREFACTOR for weat/bliz ~1s2 (colour 0x808080, op 0x90) at
    // Beaucedine Glacier: 0xA8A8A9 at Vana 11:02 and 0x8F8F94 near 15:50
    // (docs/particle-environment-light-op90-observations-20261129.json).
    #[test]
    fn real_dat_blizzard_light_matches_the_reference_texture_factor() {
        const BEAUCEDINE_GLACIER: u16 = 111;
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let file_id =
            crate::zone_dat::effective_zone_dat_file_id(Some(BEAUCEDINE_GLACIER), None).unwrap();
        let bytes = std::fs::read(root.resolve(file_id).unwrap().path_under(&root)).unwrap();
        let sets = collect_zone_weather_sets(&bytes);
        for (minutes, live) in [(662, [0xA8, 0xA8, 0xA9]), (950, [0x8F, 0x8F, 0x94])] {
            let rec = sample_weather(&sets.by_type[b"bliz"].outdoor, minutes).unwrap();
            let term = rec.environment_light.term(rec.indoors);
            for (channel, want) in live.into_iter().enumerate() {
                let got = (128.0 * term[channel]).trunc() as i32;
                assert!(
                    (got - want).abs() <= 2,
                    "minute {minutes} channel {channel}: {got:#x} vs {want:#x}"
                );
            }
        }
    }

    #[test]
    fn real_zone_dat_area_environments_differ_from_the_zone_when_install_present() {
        const SOUTHERN_SAN_DORIA: u16 = 230;
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let file_id =
            crate::zone_dat::effective_zone_dat_file_id(Some(SOUTHERN_SAN_DORIA), None).unwrap();
        let loc = root.resolve(file_id).unwrap();
        let bytes = std::fs::read(loc.path_under(&root)).unwrap();
        let sets = collect_zone_weather_sets(&bytes);

        let zone_fog = sets.by_type[b"suny"].outdoor[0].fog_landscape;
        for area in [b"ev01", b"ev02"] {
            let id = crate::mzb::area_resource_id_from_dir_name(area);
            let by_type = sets.by_area.get(&id).unwrap_or_else(|| {
                panic!(
                    "zone {SOUTHERN_SAN_DORIA} lost area {:?}",
                    area.escape_ascii()
                )
            });
            assert_ne!(
                by_type[b"suny"].outdoor[0].fog_landscape,
                zone_fog,
                "area {:?} collapsed onto the zone environment",
                area.escape_ascii()
            );
        }
    }

    #[test]
    fn time_name_parses_hhmm_to_minutes() {
        assert_eq!(parse_time_name(b"0000").unwrap(), 0);
        assert_eq!(parse_time_name(b"0600").unwrap(), 360);
        assert_eq!(parse_time_name(b"1230").unwrap(), 750);
        assert_eq!(parse_time_name(b"2359").unwrap(), 23 * 60 + 59);
    }

    #[test]
    fn time_name_rejects_bad_input() {
        assert!(parse_time_name(b"abcd").is_err());
        assert!(parse_time_name(b"2400").is_err());
        assert!(parse_time_name(b"1260").is_err());
    }

    #[test]
    fn weather_record_round_trips_through_a_synthetic_payload() {
        let mut body = [0u8; WEATHER_DATA_SIZE];

        body[12] = 0xFF;
        body[13] = 0xC8;
        body[14] = 0x64;
        body[15] = 0x80;

        body[28..32].copy_from_slice(&100.0f32.to_le_bytes());

        body[36..40].copy_from_slice(&1.0f32.to_le_bytes());
        body[68..72].copy_from_slice(&0.75f32.to_le_bytes());

        body[76] = 0x11;
        body[77] = 0x22;
        body[78] = 0x33;

        body[108] = 0xFF;
        body[109] = 0x10;
        body[110] = 0x20;
        body[111] = 0x40;

        body[152..156].copy_from_slice(&0.5f32.to_le_bytes());

        let rec = parse_weather_record(b"1200", &body).unwrap();
        assert_eq!(rec.time_minutes, 720);
        // sunlight bytes FF,C8,64 * mul 1.0 decode untinted.
        assert_eq!(rec.sunlight_diffuse_entity[0], 255.0 / 255.0);
        assert_eq!(rec.sunlight_diffuse_entity[1], 200.0 / 255.0);
        assert_eq!(rec.sunlight_diffuse_entity[2], 100.0 / 255.0);
        assert_eq!(rec.sunlight_diffuse_entity[3], 128.0 / 128.0);
        assert_eq!(rec.max_fog_dist_entity, 100.0);
        assert_eq!(rec.diffuse_mul_entity, 1.0);
        assert_eq!(rec.diffuse_mul_landscape, 0.75);
        assert_eq!(rec.skybox_colors[0][0], 1.0);
        assert_eq!(rec.skybox_altitudes[3], 0.5);
        assert_eq!(
            rec.background_color,
            [
                0x11 as f32 / 255.0,
                0x22 as f32 / 255.0,
                0x33 as f32 / 255.0,
                0.0
            ]
        );
    }

    // Retail-byte guard (skips without an install). The sky dome shader reads
    // these as polar-angle fractions spanning horizon -> zenith, so the domain is
    // load-bearing: if a shipped record ever went negative or non-monotonic, the
    // `asin` lookup in skybox.wgsl would bracket against garbage. Measured across
    // the shipped zone DATs: every non-empty record pins ring 0 at exactly 0.0 and
    // ring 7 at exactly 1.0, with no violations.
    #[test]
    fn real_dat_skybox_altitudes_span_zero_to_one_monotonically() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let mut records = 0u32;
        for &(zone, file_id) in crate::zone_dat::ZONE_DAT_TABLE {
            let Ok(loc) = root.resolve(file_id) else {
                continue;
            };
            let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
                continue;
            };
            for set in collect_zone_weather_sets(&bytes).by_type.values() {
                for rec in set.outdoor.iter().chain(set.indoor.iter()) {
                    let a = rec.skybox_altitudes;
                    if a.iter().all(|v| *v == 0.0) {
                        continue;
                    }
                    records += 1;
                    assert_eq!(a[0], 0.0, "zone {zone} ring 0 is the horizon");
                    assert_eq!(a[7], 1.0, "zone {zone} ring 7 is the zenith");
                    assert!(
                        a.iter().all(|v| (0.0..=1.0).contains(v)),
                        "zone {zone} elevation outside [0,1]: {a:?}"
                    );
                    assert!(
                        a.windows(2).all(|w| w[1] >= w[0]),
                        "zone {zone} elevations not monotonic: {a:?}"
                    );
                }
            }
        }
        assert!(records > 1000, "expected a real corpus, saw {records}");
    }

    #[test]
    fn diffuse_color_decodes_without_tint() {
        let c = 0x00_40_40_40; // r=g=b=0x40 (64), a=0
        let out = diffuse_to_color(c, 1.5);
        let want = 64.0f32 / 255.0 * 1.5;
        assert!(out[..3].iter().all(|ch| (ch - want).abs() < 1e-6));

        // Overbright values are not clamped at decode.
        let out2 = diffuse_to_color(0x00_FF_FF_FF, 1.5);
        assert!(out2[..3].iter().all(|ch| (ch - 1.5).abs() < 1e-6));
    }

    fn assert_rgb(got: [f32; 4], want: [f32; 3]) {
        for i in 0..3 {
            assert!(
                (got[i] - want[i]).abs() < 1e-5,
                "channel {i}: got {got:?}, want {want:?}"
            );
        }
    }

    #[test]
    fn diffuse_tint_applies_only_when_every_channel_is_below_threshold() {
        let low = tint_diffuse_light([0.5, 0.6, 0.7, 1.0]);
        assert_rgb(
            low,
            [0.5 * 1.3917, 0.6 * 1.3606, (0.7f32 * 1.4529).min(1.0)],
        );
        assert_eq!(low[3], 1.0);

        // Exactly 0.8 is not below the strict threshold.
        assert_rgb(tint_diffuse_light([0.5, 0.5, 0.8, 1.0]), [0.5, 0.5, 0.8]);
        // An untinted light keeps channels above 1.0.
        assert_rgb(tint_diffuse_light([1.5, 0.2, 0.9, 0.0]), [1.5, 0.2, 0.9]);
        assert_rgb(
            tint_diffuse_light([1.118, 0.7, 0.5, 1.0]),
            [1.118, 0.7, 0.5],
        );
    }

    fn mk_diffuse_rec(time: u32, diffuse: [f32; 4]) -> WeatherRecord {
        WeatherRecord {
            sunlight_diffuse_entity: diffuse,
            moonlight_diffuse_entity: diffuse,
            sunlight_diffuse_landscape: diffuse,
            moonlight_diffuse_landscape: diffuse,
            ..mk_rec(time, 1.0)
        }
    }

    fn assert_all_diffuse(rec: &WeatherRecord, want: [f32; 3]) {
        assert_rgb(rec.sunlight_diffuse_entity, want);
        assert_rgb(rec.moonlight_diffuse_entity, want);
        assert_rgb(rec.sunlight_diffuse_landscape, want);
        assert_rgb(rec.moonlight_diffuse_landscape, want);
    }

    #[test]
    fn the_record_draws_a_sky_only_above_two_bands() {
        let mut body = [0u8; WEATHER_DATA_SIZE];
        for (bands, drawn) in [(0, false), (2, false), (3, true), (10, true)] {
            body[94] = bands;
            let rec = parse_weather_record(b"1200", &body).unwrap();
            assert_eq!((rec.sky_bands, rec.draws_sky()), (bands, drawn));
        }
    }

    #[test]
    fn the_band_count_blends_by_whole_steps_and_starts_the_sky_at_three() {
        let of = |bands: u8| {
            let mut body = [0u8; WEATHER_DATA_SIZE];
            body[94] = bands;
            parse_weather_record(b"1200", &body).unwrap()
        };
        let (none, full) = (of(0), of(10));
        for (t, bands, drawn) in [(0.29, 2, false), (0.3, 3, true)] {
            let rec = blend_weather_records(&none, &full, t);
            assert_eq!((rec.sky_bands, rec.draws_sky()), (bands, drawn), "at {t}");
        }
        assert_eq!(blend_weather_records(&full, &none, 0.29).sky_bands, 8);
    }

    #[test]
    fn sample_tints_interpolated_light_not_keyframes() {
        // Each key has one channel at or above 0.8, so neither key is tinted.
        // Their midpoint has every channel below 0.8.
        let records = vec![
            mk_diffuse_rec(1080, [0.9, 0.6, 0.5, 1.0]),
            mk_diffuse_rec(1200, [0.5, 0.6, 0.9, 1.0]),
        ];
        assert_all_diffuse(&sample_weather(&records, 1080).unwrap(), [0.9, 0.6, 0.5]);
        assert_all_diffuse(&sample_weather(&records, 1200).unwrap(), [0.5, 0.6, 0.9]);

        let mid = sample_weather(&records, 1140).unwrap();
        assert_all_diffuse(
            &mid,
            [0.7 * 1.3917, 0.6 * 1.3606, (0.7f32 * 1.4529).min(1.0)],
        );
        assert!((mid.sunlight_diffuse_entity[2] - 1.0).abs() < 1e-6);
    }

    /// Cirdas Caverns (zone 270) in fine weather has these two terrain sun keys. The reference
    /// drops the untinted light between 7:03 and 7:14
    /// (docs/actor-ground-shadow-paired-observations-implement-1462-shadow19-20261222.json).
    #[test]
    fn a_slow_light_crosses_the_tint_threshold_on_a_whole_byte() {
        let key = |name: &[u8; 4], sun: [u8; 3], mul: f32| {
            let mut body = [0u8; WEATHER_DATA_SIZE];
            body[44..47].copy_from_slice(&sun);
            body[68..72].copy_from_slice(&mul.to_le_bytes());
            parse_weather_record(name, &body).unwrap()
        };
        let records = [
            key(b"0000", [119, 136, 119], 1.37),
            key(b"1200", [131, 145, 128], 1.5),
        ];
        let green = |hour: u32, minute: u32| {
            sample_weather(&records, hour * 60 + minute)
                .unwrap()
                .sunlight_diffuse_landscape[1]
        };
        assert_eq!(green(7, 3), 1.0, "the tint clamps before the switch");
        assert!(green(7, 14) < 0.81, "untinted after the switch");
        let switch = (0..720)
            .find(|m| green(m / 60, m % 60) < 0.9)
            .expect("the light switches before noon");
        assert_eq!((switch / 60, switch % 60), (7, 6));
    }

    #[test]
    fn stored_colours_blend_by_whole_steps_toward_the_next_key() {
        let of = |c: [u8; 4]| StoredColours {
            background: c,
            ..Default::default()
        };
        let mid = of([10, 200, 0, 128]).blend(&of([20, 190, 1, 128]), 0.59);
        assert_eq!(
            mid.background,
            [15, 195, 0, 128],
            "each step drops its fraction"
        );
        let (a, b) = (of([10, 200, 0, 128]), of([20, 190, 1, 128]));
        assert_eq!(a.blend(&b, 0.0), a);
        assert_eq!(a.blend(&b, 1.0), b);
    }

    #[test]
    fn sample_blends_fog_keyframes_as_stored_bytes() {
        let key = |name: &[u8; 4], fog: [u8; 3]| {
            let mut body = [0u8; WEATHER_DATA_SIZE];
            body[56..59].copy_from_slice(&fog);
            parse_weather_record(name, &body).unwrap()
        };
        let records = [key(b"1800", [82, 58, 46]), key(b"2100", [37, 33, 52])];
        let fog = sample_weather(&records, 20 * 60 + 5).unwrap().fog_landscape;
        assert_eq!(fog[..3], [51.0, 41.0, 50.0].map(|c: f32| c / 255.0));
    }

    #[test]
    fn sample_leaves_light_untinted_while_a_channel_is_above_threshold() {
        // Keys straddle 0.8 in blue: one key would be tinted alone, the other not.
        let records = vec![
            mk_diffuse_rec(1080, [0.3, 0.4, 1.2, 1.0]),
            mk_diffuse_rec(1200, [0.3, 0.4, 0.6, 1.0]),
        ];
        // Blue is 0.9 at 1140: untinted, every channel below 1.0.
        assert_all_diffuse(&sample_weather(&records, 1140).unwrap(), [0.3, 0.4, 0.9]);
        // Blue is 1.2 at the first key: untinted and left above 1.0.
        assert_all_diffuse(&sample_weather(&records, 1080).unwrap(), [0.3, 0.4, 1.2]);
        // Blue is 0.75 at 1170: tinted, then clamped.
        assert_all_diffuse(
            &sample_weather(&records, 1170).unwrap(),
            [0.3 * 1.3917, 0.4 * 1.3606, (0.75f32 * 1.4529).min(1.0)],
        );
    }

    #[test]
    fn sample_tints_a_single_record() {
        let records = vec![mk_diffuse_rec(0, [0.5, 0.5, 0.5, 1.0])];
        assert_all_diffuse(
            &sample_weather(&records, 720).unwrap(),
            [0.5 * 1.3917, 0.5 * 1.3606, 0.5 * 1.4529],
        );
    }

    #[test]
    fn ambient_color_biases_on_raw_byte_and_ceilings_at_half() {
        // Low raw bytes (<0xCC) => bias, then bias*byte/510.
        let c = 0x00_40_40_40;
        let out = ambient_to_color(c);
        assert!((out[0] - 1.4 * 64.0 / 510.0).abs() < 1e-6);
        assert!((out[1] - 1.36 * 64.0 / 510.0).abs() < 1e-6);
        assert!((out[2] - 1.45 * 64.0 / 510.0).abs() < 1e-6);

        // A channel >= 0xCC (204) => no bias; and the 0.5 ceiling caps high values.
        let hi = 0x00_FF_FF_FF; // all 255 >= 204, no bias; 255/510=0.5 exactly
        let out2 = ambient_to_color(hi);
        assert!((out2[0] - 0.5).abs() < 1e-6);
        assert!((out2[1] - 0.5).abs() < 1e-6);
        assert!((out2[2] - 0.5).abs() < 1e-6);
    }

    // research/xim EnvironmentSection.kt getDirectionOfIndoorDiffuseLight: signed byte components / 128,
    // normalized, negated; zero input is the "no indoor light" sentinel.
    #[test]
    fn indoor_direction_reads_signed_bytes() {
        // r=0, g=0x80 (-128 -> -1.0), b=0: straight "down" in signed space,
        // negated to the +y to-light vector (FFXI Y-down: light from below-ground
        // bounce is -y; +y here means the light points from below the horizon up).
        let d = indoor_light_direction(0x00_00_80_00);
        assert!((d[0]).abs() < 1e-6 && (d[1] - 1.0).abs() < 1e-6 && (d[2]).abs() < 1e-6);

        // r=0x7F (+127/128), g=b=0 -> unit -x after negation.
        let d = indoor_light_direction(0x00_00_00_7F);
        assert!((d[0] + 1.0).abs() < 1e-6);

        assert_eq!(indoor_light_direction(0), [0.0, 0.0, 0.0]);

        // Normalized regardless of magnitude.
        let d = indoor_light_direction(0x00_20_40_40);
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        assert!((len - 1.0).abs() < 1e-5);
    }

    #[test]
    fn weather_record_rejects_short_payload() {
        let short = [0u8; WEATHER_DATA_SIZE - 1];
        let err = parse_weather_record(b"0000", &short).unwrap_err();
        assert!(matches!(err, DatError::Weather(_)));
    }

    // docs/particle-environment-light-op90-observations-20261129.json: sun plus ambient by
    // day, moon plus ambient when it is brighter, never the moon branch indoors.
    #[test]
    fn environment_light_picks_the_brighter_sum_outdoors() {
        let light = EnvironmentLight {
            sun: [0.5, 0.5, 0.5],
            moon: [0.1, 0.1, 0.2],
            ambient: [0.25, 0.25, 0.25],
        };
        assert_eq!(light.term(false), [0.75, 0.75, 0.75]);
        let night = EnvironmentLight {
            sun: [0.0; 3],
            ..light
        };
        assert_eq!(night.term(false), [0.35, 0.35, 0.45]);
        assert_eq!(night.term(true), [0.25, 0.25, 0.25]);
    }

    #[test]
    fn environment_light_reads_the_raw_entity_bytes() {
        let mut body = [0u8; WEATHER_DATA_SIZE];
        body[12..15].copy_from_slice(&[255, 128, 0]);
        body[16..19].copy_from_slice(&[0, 51, 102]);
        body[20..23].copy_from_slice(&[10, 20, 30]);
        body[36..40].copy_from_slice(&1.5f32.to_le_bytes());
        let rec = parse_weather_record(b"1200", &body).unwrap();
        assert_eq!(rec.environment_light.sun, [1.0, 128.0 / 255.0, 0.0]);
        assert_eq!(rec.environment_light.moon, [0.0, 0.2, 0.4]);
        assert_eq!(
            rec.environment_light.ambient,
            [10.0 / 255.0, 20.0 / 255.0, 30.0 / 255.0]
        );
    }

    fn mk_rec(time: u32, brightness: f32) -> WeatherRecord {
        WeatherRecord {
            time_minutes: time,
            indoors: false,
            overhead_light: false,
            sunlight_diffuse_entity: [0.0; 4],
            moonlight_diffuse_entity: [0.0; 4],
            environment_light: EnvironmentLight::default(),
            indoor_light_dir_entity: [0.0; 3],
            ambient_entity: [0.0; 4],
            fog_entity: [0.0; 4],
            max_fog_dist_entity: 0.0,
            min_fog_dist_entity: 0.0,
            diffuse_mul_entity: brightness,
            sunlight_diffuse_landscape: [0.0; 4],
            moonlight_diffuse_landscape: [0.0; 4],
            indoor_light_dir_landscape: [0.0; 3],
            zone_light_dir_landscape: None,
            ambient_landscape: [0.0; 4],
            fog_landscape: [0.0; 4],
            max_fog_dist_landscape: 0.0,
            min_fog_dist_landscape: 0.0,
            diffuse_mul_landscape: brightness,
            fog_offset: 0.0,
            max_far_clip: 0.0,
            sky_bands: 0,
            background_color: [0.0; 4],
            skybox_colors: [[0.0; 4]; 8],
            skybox_altitudes: [0.0; 8],
            stored: None,
        }
    }

    fn indoor_rec(sun: u32, direction: u32, ambient: u32, fog: u32) -> WeatherRecord {
        let mut rec = WeatherRecord {
            indoors: true,
            diffuse_mul_entity: 1.0,
            diffuse_mul_landscape: 2.0,
            indoor_light_dir_entity: indoor_light_direction(direction),
            indoor_light_dir_landscape: indoor_light_direction(direction),
            ..WeatherRecord::default()
        };
        rec.decode_colours(StoredColours {
            sun_entity: sun.to_le_bytes(),
            sun_landscape: sun.to_le_bytes(),
            ambient_entity: ambient.to_le_bytes(),
            ambient_landscape: ambient.to_le_bytes(),
            fog_entity: fog.to_le_bytes(),
            fog_landscape: fog.to_le_bytes(),
            ..StoredColours::default()
        });
        rec
    }

    /// The terrain colours of zone 182: the zone lights from above and the area from below.
    #[test]
    fn the_zone_lit_area_takes_the_zone_light_ambient_and_fog() {
        const ZONE_SUN: u32 = 0x80_67_3F_54;
        const ZONE_AMBIENT: u32 = 0x80_8F_52_64;
        const AREA_SUN: u32 = 0x80_40_80_FF;
        let mut zone = indoor_rec(ZONE_SUN, 0x00_28_0C, ZONE_AMBIENT, 0x80_20_0B_20);
        zone.max_fog_dist_landscape = 1700.0;
        zone.max_fog_dist_entity = 1700.0;
        let mut area = indoor_rec(AREA_SUN, 0x00_80_00, 0x80_A3_51_64, 0x80_16_1A_11);
        area.diffuse_mul_landscape = 1.5;
        let (zone, area) = ([zone], [area]);
        let plain = sample_weather_at(&area, 0.0).unwrap();
        let lit = |sun| sample_zone_lit_area(&area, &zone, 0.0, sun).unwrap();

        let got = lit(ZoneLitActorSun::Area);
        assert_eq!(
            got.zone_light_dir_landscape,
            Some(zone[0].indoor_light_dir_landscape)
        );
        // Blue is 103 / 255 * 1.5 = 0.606, below the threshold, so the light takes the tint.
        let want = tint_diffuse_light(diffuse_to_color(ZONE_SUN, 1.5));
        for (got, want) in got.moonlight_diffuse_landscape[..3].iter().zip(want) {
            assert!((got - want).abs() < 1e-5, "{got} {want}");
        }
        assert_eq!(
            got.sunlight_diffuse_landscape,
            plain.sunlight_diffuse_landscape
        );
        assert_eq!(
            got.indoor_light_dir_landscape,
            plain.indoor_light_dir_landscape
        );
        assert_eq!(got.ambient_landscape, ambient_to_color(ZONE_AMBIENT));
        assert_eq!(got.ambient_entity, ambient_to_color(ZONE_AMBIENT));
        assert_eq!(
            (got.fog_landscape, got.fog_entity),
            (zone[0].fog_landscape, zone[0].fog_entity)
        );
        assert_eq!(
            (got.max_fog_dist_landscape, got.max_fog_dist_entity),
            (1700.0, 1700.0)
        );

        assert_eq!(got.sunlight_diffuse_entity, plain.sunlight_diffuse_entity);
        let got = lit(ZoneLitActorSun::Zone);
        let zone_sun = sample_weather_at(&zone, 0.0)
            .unwrap()
            .sunlight_diffuse_entity;
        assert_eq!(got.sunlight_diffuse_entity[..3], zone_sun[..3]);
        assert_eq!(got.indoor_light_dir_entity, plain.indoor_light_dir_entity);
    }

    #[test]
    fn the_zone_lit_area_keeps_its_record_under_an_outdoor_zone() {
        let area = [indoor_rec(0x80_40_80_FF, 0x00_80_00, 0x80_A3_51_64, 0)];
        let zone = [mk_rec(0, 1.0)];
        assert_eq!(
            sample_zone_lit_area(&area, &zone, 0.0, ZoneLitActorSun::Zone),
            sample_weather_at(&area, 0.0)
        );
    }

    #[test]
    fn only_two_maps_give_actors_the_zone_light_colour() {
        let sun = |file| ZoneLitActorSun::of_zone_file(Some(file));
        assert_eq!(sun(232), ZoneLitActorSun::Zone);
        assert_eq!(sun(282), ZoneLitActorSun::Zone);
        assert_eq!(sun(280), ZoneLitActorSun::Area);
        assert_eq!(sun(83_914), ZoneLitActorSun::Area);
        assert_eq!(ZoneLitActorSun::of_zone_file(None), ZoneLitActorSun::Area);
    }

    #[test]
    fn sample_lerps_between_two_keyframes() {
        let records = vec![mk_rec(360, 0.0), mk_rec(720, 1.0)];

        let r = sample_weather(&records, 540).unwrap();
        assert!((r.diffuse_mul_entity - 0.5).abs() < 1e-5);
    }

    #[test]
    fn sample_blends_keys_at_their_exact_minutes() {
        // Zone 291 suny: keys at 15:00, 16:30 and 18:00; the reference weight at 16:50.5 is 0.227.
        let records = vec![mk_rec(900, 2.0), mk_rec(990, 0.0), mk_rec(1080, 1.0)];
        let r = sample_weather_at(&records, 1010.5).unwrap();
        assert!((r.diffuse_mul_entity - 20.5 / 90.0).abs() < 1e-5);
        assert!((r.diffuse_mul_entity - 0.227).abs() < 1e-3);
    }

    #[test]
    fn sample_before_an_off_hour_key_blends_from_the_previous_key() {
        let records = vec![mk_rec(900, 2.0), mk_rec(990, 0.0), mk_rec(1080, 1.0)];
        // 16:15 sits between 15:00 and 16:30, not on the 16:30 key.
        let r = sample_weather(&records, 975).unwrap();
        assert!((r.diffuse_mul_entity - 2.0 * 15.0 / 90.0).abs() < 1e-5);
    }

    #[test]
    fn sample_wraps_off_hour_keys_across_midnight() {
        let records = vec![mk_rec(90, 1.0), mk_rec(1350, 0.0)];
        let at_midnight = sample_weather(&records, 0).unwrap();
        assert!((at_midnight.diffuse_mul_entity - 0.5).abs() < 1e-5);
        let before = sample_weather_at(&records, 1400.0).unwrap();
        assert!((before.diffuse_mul_entity - 50.0 / 180.0).abs() < 1e-5);
    }

    #[test]
    fn sample_wraps_across_day_boundary() {
        let records = vec![mk_rec(120, 1.0), mk_rec(1320, 0.0)];
        let r = sample_weather(&records, 0).unwrap();
        assert!(
            (r.diffuse_mul_entity - 0.5).abs() < 1e-5,
            "wrap midpoint got brightness {}",
            r.diffuse_mul_entity
        );
    }

    #[test]
    fn sample_returns_none_on_empty() {
        let records: Vec<WeatherRecord> = vec![];
        assert!(sample_weather(&records, 720).is_none());
    }

    fn synth_chunk(name: &[u8; 4], kind: u8, body: &[u8]) -> Vec<u8> {
        let total = 16 + body.len();
        let padded_total = total.div_ceil(16) * 16;
        let pad = padded_total - total;
        let size_units = (padded_total / 16) as u32;
        let value = (size_units << 7) | (kind as u32 & crate::chunk::CHUNK_KIND_MASK);

        let mut out = Vec::with_capacity(padded_total);
        out.extend_from_slice(name);
        out.extend_from_slice(&value.to_le_bytes());
        out.extend(std::iter::repeat_n(0u8, 8));
        out.extend_from_slice(body);
        out.extend(std::iter::repeat_n(0u8, pad));
        out
    }

    fn weather_body(skybox0_r: u8) -> [u8; WEATHER_DATA_SIZE] {
        let mut body = [0u8; WEATHER_DATA_SIZE];
        body[36..40].copy_from_slice(&1.0f32.to_le_bytes());
        body[68..72].copy_from_slice(&1.0f32.to_le_bytes());
        body[108] = skybox0_r;
        body
    }

    fn dir_open(name: &[u8; 4]) -> Vec<u8> {
        synth_chunk(name, 0x01, &[0u8; 16])
    }

    fn dir_close() -> Vec<u8> {
        synth_chunk(b"end\0", 0x00, &[0u8; 16])
    }

    // Mirrors the real f_ro tree: weat/{clod,suny}/ each with its own per-hour
    // 0x2F set and an indo/ indoor subdir.
    #[test]
    fn weather_sets_group_by_type_and_indoor() {
        let mut buf = Vec::new();
        buf.extend(dir_open(b"weat"));
        {
            buf.extend(dir_open(b"clod"));
            buf.extend(synth_chunk(b"0000", 0x2F, &weather_body(0x10)));
            buf.extend(synth_chunk(b"1200", 0x2F, &weather_body(0x11)));
            {
                buf.extend(dir_open(b"indo"));
                buf.extend(synth_chunk(b"0600", 0x2F, &weather_body(0x12)));
                buf.extend(dir_close());
            }
            buf.extend(dir_close());

            buf.extend(dir_open(b"suny"));
            buf.extend(synth_chunk(b"0600", 0x2F, &weather_body(0x20)));
            buf.extend(dir_close());
        }
        buf.extend(dir_close());

        let sets = collect_zone_weather_sets(&buf);
        assert_eq!(sets.by_type.len(), 2);

        let clod = sets.by_type.get(b"clod").expect("clod set");
        assert_eq!(clod.outdoor.len(), 2);
        assert_eq!(clod.outdoor[0].time_minutes, 0);
        assert_eq!(clod.outdoor[1].time_minutes, 720);
        assert_eq!(clod.indoor.len(), 1);
        assert_eq!(clod.indoor[0].time_minutes, 360);

        let suny = sets.by_type.get(b"suny").expect("suny set");
        assert_eq!(suny.outdoor.len(), 1);
        assert!(suny.indoor.is_empty());
    }

    // No cross-type dedup: a 0x2F record at the same hour exists independently in
    // each weather type's set (the old flat dedup_by_key collapsed these).
    #[test]
    fn weather_sets_do_not_dedup_across_types() {
        let mut buf = Vec::new();
        buf.extend(dir_open(b"weat"));
        buf.extend(dir_open(b"clod"));
        buf.extend(synth_chunk(b"1200", 0x2F, &weather_body(0x10)));
        buf.extend(dir_close());
        buf.extend(dir_open(b"suny"));
        buf.extend(synth_chunk(b"1200", 0x2F, &weather_body(0x20)));
        buf.extend(dir_close());
        buf.extend(dir_close());

        let sets = collect_zone_weather_sets(&buf);
        assert_eq!(sets.by_type.get(b"clod").unwrap().outdoor.len(), 1);
        assert_eq!(sets.by_type.get(b"suny").unwrap().outdoor.len(), 1);
        assert_ne!(
            sets.by_type.get(b"clod").unwrap().outdoor[0].skybox_colors[0][0],
            sets.by_type.get(b"suny").unwrap().outdoor[0].skybox_colors[0][0],
        );
    }

    // Pins the weather.h id ordering -> weat subdir rows.
    #[test]
    fn weather_type_id_maps_lsb_ids_to_subdirs() {
        // Every row of XIClient WeatherCondition.cpp `WeatherTable1`, in
        // DAT byte order. All 20 are distinct: retail authors one `weat/<tag>`
        // subtree per weather id, it does not collapse them onto a smaller set.
        const EXPECTED: [WeatherTypeId; 20] = [
            *b"fine", *b"suny", *b"clod", *b"mist", *b"dryw", *b"heat", *b"rain", *b"squl",
            *b"dust", *b"sand", *b"wind", *b"stom", *b"snow", *b"bliz", *b"thdr", *b"bolt",
            *b"aura", *b"ligt", *b"fogd", *b"dark",
        ];
        for (id, want) in EXPECTED.iter().enumerate() {
            assert_eq!(weather_type_id(id as u16), *want, "weather id {id}");
        }
        let distinct: std::collections::BTreeSet<_> = EXPECTED.iter().collect();
        assert_eq!(distinct.len(), EXPECTED.len());
    }

    // `None` is "no weather received", NOT weather id 0. Those were the same tag
    // only while the table collapsed ids 0 and 1; retail row 0 is `fine`, so an
    // unknown-marker of 0 silently starts asking for a container 72 of the 298
    // weat-bearing zones do not ship.
    #[test]
    fn unknown_weather_resolves_to_the_fallback_not_row_zero() {
        assert_eq!(weather_type_id_or_default(None), WEATHER_TYPE_FALLBACK);
        assert_eq!(weather_type_id_or_default(Some(0)), *b"fine");
        assert_ne!(weather_type_id_or_default(None), weather_type_id(0));
        assert_eq!(weather_type_id_or_default(Some(6)), *b"rain");
    }

    #[test]
    fn weather_type_id_falls_back_to_suny_out_of_range() {
        assert_eq!(weather_type_id(20), WEATHER_TYPE_FALLBACK);
        assert_eq!(weather_type_id(255), WEATHER_TYPE_FALLBACK);
        assert_eq!(WEATHER_TYPE_FALLBACK, *b"suny");
    }

    fn cue(time_minutes: u32, se_id: u32) -> AmbientCue {
        AmbientCue {
            time_minutes,
            se_id,
            loops: true,
        }
    }

    // WeatherTransition.cpp WeatherTransition::FindPrevSound picks the greatest activate time strictly earlier than
    // now and otherwise the LAST candidate enumerated, which is what makes a 06:00/18:00
    // pair wrap: before dawn the night bed is the trailing key, not the nearest one.
    #[test]
    fn ambient_selection_takes_the_greatest_earlier_key_else_the_last() {
        let day_night = [cue(360, 1005), cue(1080, 1007)];
        assert_eq!(select_ambient(&day_night, 359).unwrap().se_id, 1007);
        assert_eq!(select_ambient(&day_night, 360).unwrap().se_id, 1005);
        assert_eq!(select_ambient(&day_night, 1079).unwrap().se_id, 1005);
        assert_eq!(select_ambient(&day_night, 1080).unwrap().se_id, 1007);
        assert_eq!(select_ambient(&day_night, 1439).unwrap().se_id, 1007);

        // f_hi's four-key twilight set: 04:30 and 16:30 share one bed.
        let twilight = [cue(270, 10), cue(450, 11), cue(990, 12), cue(1170, 13)];
        assert_eq!(select_ambient(&twilight, 300).unwrap().se_id, 10);
        assert_eq!(select_ambient(&twilight, 1020).unwrap().se_id, 12);

        assert!(select_ambient(&[], 720).is_none());
    }

    // Retail's fallback is "last enumerated", so DAT order is load-bearing and the cue
    // lists must not be sorted the way the 0x2F record sets are.
    #[test]
    fn ambient_fallback_follows_dat_order_not_key_order() {
        let reversed = [cue(1080, 1007), cue(360, 1005)];
        assert_eq!(select_ambient(&reversed, 0).unwrap().se_id, 1005);
    }

    fn ambient_zone_dat(file_id: u32) -> Option<ZoneWeatherSets> {
        let root = crate::archive::open_test_install()?;
        let loc = root.resolve(file_id).ok()?;
        let bytes = std::fs::read(loc.path_under(&root)).ok()?;
        Some(collect_zone_weather_sets(&bytes))
    }

    // Measured beds: West Ronfaure's day/night pair plus its indoor bed, Southern San
    // d'Oria's wind pair, and Ru'Lude Gardens' thunder bed. The `thnd` Sep sitting beside
    // that last one is a sound generator's payload (`set1`/`set2` at [-120,-20,120] and
    // [100,-30,-140]) and must NOT enter the bed list.
    #[test]
    fn real_dat_ambient_beds_match_the_shipped_keys() {
        const WEST_RONFAURE: u32 = 200;
        const SOUTHERN_SAN_DORIA: u32 = 230;
        const RULUDE_GARDENS: u32 = 101;

        let Some(f_ro) = ambient_zone_dat(WEST_RONFAURE) else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let suny = &f_ro.by_type[b"suny"];
        assert_eq!(
            suny.outdoor_ambient,
            vec![cue(360, 1005), cue(1080, 1007)],
            "f_ro weat/suny beds"
        );
        assert_eq!(suny.indoor_ambient, vec![cue(0, 1056)]);
        assert_eq!(suny.ambient(true), suny.indoor_ambient);
        assert_eq!(suny.ambient(false), suny.outdoor_ambient);

        let f_tu = ambient_zone_dat(SOUTHERN_SAN_DORIA).unwrap();
        assert_eq!(
            f_tu.by_type[b"wind"].outdoor_ambient,
            vec![cue(360, 1037), cue(1080, 1039)]
        );

        let s_ju = ambient_zone_dat(RULUDE_GARDENS).unwrap();
        let thdr = &s_ju.by_type[b"thdr"];
        assert_eq!(thdr.outdoor_ambient, vec![cue(0, 1096)]);
        assert!(
            !thdr.outdoor_ambient.iter().any(|c| c.se_id == 2020),
            "`thnd` is a generator payload, not a bed: {:?}",
            thdr.outdoor_ambient
        );
    }

    #[test]
    fn place_code_splits_the_beds_on_the_indo_container() {
        let set = WeatherSet {
            outdoor_ambient: vec![cue(360, 1005), cue(1080, 1007)],
            indoor_ambient: vec![cue(0, 1056)],
            has_indoor_dir: true,
            ..Default::default()
        };
        assert_eq!(set.ambient(true), [cue(0, 1056)]);
        assert_eq!(set.ambient(false), [cue(360, 1005), cue(1080, 1007)]);

        let silent = WeatherSet {
            outdoor_ambient: vec![cue(0, 1090)],
            has_indoor_dir: true,
            ..Default::default()
        };
        assert!(
            silent.ambient(true).is_empty(),
            "an indo without beds is silent"
        );

        let no_indo = WeatherSet {
            outdoor_ambient: vec![cue(0, 1090)],
            ..Default::default()
        };
        assert_eq!(no_indo.ambient(true), [cue(0, 1090)]);
    }

    // The reference sound log (game 30261102_0) has se 1056 in West Ronfaure at 14:22
    // and 22:50, and se 1081 in Southern San d'Oria at 13:54 and 23:00.
    #[test]
    fn real_dat_place_code_selects_the_reference_beds() {
        const WEST_RONFAURE_DAT: u32 = 200;
        const SOUTHERN_SAN_DORIA_DAT: u32 = 330;
        let Some(f_ro) = ambient_zone_dat(WEST_RONFAURE_DAT) else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let day = 14 * 60 + 22;
        let night = 22 * 60 + 50;
        for tag in [b"suny", b"clod", b"mist", b"fine"] {
            let beds = f_ro.by_type[tag].ambient(true);
            for minute in [day, night] {
                assert_eq!(select_ambient(beds, minute).unwrap().se_id, 1056);
            }
        }
        let s_sd = ambient_zone_dat(SOUTHERN_SAN_DORIA_DAT).unwrap();
        let beds = s_sd.by_type[b"suny"].ambient(false);
        for minute in [13 * 60 + 54, 23 * 60] {
            assert_eq!(select_ambient(beds, minute).unwrap().se_id, 1081);
        }
    }

    // Census guard: an over- or under-collecting filter is silent otherwise. Measured over
    // every shipped zone DAT — 1,976 outdoor and 738 indoor candidates, none of them
    // parented by `extr`, and no weather-type dir carrying more than four outdoor beds.
    #[test]
    fn real_dat_ambient_census_matches_the_measured_corpus() {
        const MIN_OUTDOOR: usize = 1900;
        const MIN_INDOOR: usize = 700;
        const MAX_BEDS_PER_DIR: usize = 4;

        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let mut seen = std::collections::HashSet::new();
        let (mut outdoor, mut indoor) = (0usize, 0usize);
        for &(_zone, file_id) in crate::zone_dat::ZONE_DAT_TABLE {
            if !seen.insert(file_id) {
                continue;
            }
            let Ok(loc) = root.resolve(file_id) else {
                continue;
            };
            let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
                continue;
            };
            for (tag, set) in collect_zone_weather_sets(&bytes).by_type {
                assert!(
                    set.outdoor_ambient.len() <= MAX_BEDS_PER_DIR,
                    "DAT {file_id} weat/{} has {} beds",
                    String::from_utf8_lossy(&tag),
                    set.outdoor_ambient.len()
                );
                outdoor += set.outdoor_ambient.len();
                indoor += set.indoor_ambient.len();
            }
        }
        assert!(outdoor >= MIN_OUTDOOR, "outdoor beds: {outdoor}");
        assert!(indoor >= MIN_INDOOR, "indoor beds: {indoor}");
    }

    // `f_tu/fser/0111` is a footstep Sep whose name is a valid HHMM by coincidence. The
    // area-container arm treats every dir beside `weat` as a weather-type parent, so
    // without the weat-only gate it would register `fser` as an area full of beds.
    #[test]
    fn real_dat_seps_outside_weat_are_never_beds() {
        const SOUTHERN_SAN_DORIA: u32 = 230;
        let Some(sets) = ambient_zone_dat(SOUTHERN_SAN_DORIA) else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        for (area, by_type) in &sets.by_area {
            for (tag, set) in by_type {
                assert!(
                    set.outdoor_ambient.is_empty() && set.indoor_ambient.is_empty(),
                    "area {area:#x} tag {} collected beds outside weat/",
                    String::from_utf8_lossy(tag)
                );
            }
        }
    }

    #[test]
    fn a_record_outside_a_weat_subtree_belongs_to_no_weather() {
        let buf = synth_chunk(b"1200", 0x2F, &weather_body(0x10));
        assert!(collect_zone_weather_sets(&buf).is_empty());
    }

    #[test]
    fn the_record_without_weather_is_grey_overhead_light_and_near_fog() {
        let rec = sample_weather(&[WeatherRecord::without_weather()], 720).unwrap();
        assert!(rec.overhead_light && !rec.indoors && !rec.draws_sky());
        let grey: f32 = 128.0 / 255.0;
        for light in [
            rec.sunlight_diffuse_entity,
            rec.moonlight_diffuse_entity,
            rec.sunlight_diffuse_landscape,
            rec.moonlight_diffuse_landscape,
        ] {
            for (channel, tint) in light.iter().zip(DIFFUSE_TINT) {
                assert!((channel - grey * tint).abs() < 1e-6);
            }
        }
        assert_eq!(rec.ambient_landscape, ambient_to_color(0x8080_8080));
        assert_eq!(rec.ambient_entity, rec.ambient_landscape);
        assert_eq!(rec.fog_landscape[..3], [grey; 3]);
        assert_eq!(rec.background_color[..3], [0.0; 3]);
        assert_eq!(
            (rec.min_fog_dist_landscape, rec.max_fog_dist_landscape),
            (80.0, 100.0)
        );
        assert_eq!(rec.max_far_clip, 100.0);
    }

    /// The installed weather directories of Pso'Xja and Tavnazian Safehold.
    #[test]
    fn real_dat_psoxja_ships_neither_fine_nor_the_fallback() {
        const PSOXJA: u32 = 109;
        const TAVNAZIAN_SAFEHOLD: u32 = 126;
        let (Some(psoxja), Some(safehold)) = (
            ambient_zone_dat(PSOXJA),
            ambient_zone_dat(TAVNAZIAN_SAFEHOLD),
        ) else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let mut tags: Vec<_> = psoxja.by_type.keys().copied().collect();
        tags.sort_unstable();
        assert_eq!(tags, [*b"bliz", *b"clod", *b"fogd", *b"mist", *b"snow"]);
        assert!(!safehold.by_type.contains_key(b"fine"));
        assert!(safehold.by_type.contains_key(&WEATHER_TYPE_FALLBACK));
    }

    #[test]
    fn forecast_uses_byte_values_and_whole_head_strides() {
        let mut heads = [0; FORECAST_HEADS_LOW];
        heads[0] = 2;
        let stride = FORECAST_DAYS as usize * FORECAST_VALUES_PER_DAY;
        let mut data = vec![0; 3 * stride];
        data[2 * stride..2 * stride + 3].copy_from_slice(&[1, 2, 255]);
        let forecast =
            WeatherForecast::from_parts(heads, data, [0; FORECAST_HEADS_HIGH], Vec::new());
        assert_eq!(forecast.values(0, 0), Some([1, 2, 255]));
    }

    fn synth_forecast() -> WeatherForecast {
        let heads = [0; FORECAST_HEADS_LOW];
        let data: Vec<u8> = (0..FORECAST_BYTES_PER_HEAD).map(|i| i as u8).collect();
        WeatherForecast::from_parts(heads, data.clone(), [0; FORECAST_HEADS_HIGH], data)
    }

    #[test]
    fn forecast_values_index_the_head_and_day() {
        let fc = synth_forecast();
        assert_eq!(fc.values(5, 10), Some([30, 31, 32]));
        assert_eq!(fc.values(105, 0), Some([0, 1, 2]));
        assert_eq!(fc.values(5, FORECAST_DAYS), fc.values(5, 0));
        assert_eq!(fc.values(0, FORECAST_DAYS - 1), Some([77, 78, 79]));
    }

    #[test]
    fn forecast_bank_selection_preserves_consumer_head_mapping() {
        let mut low = [0; FORECAST_HEADS_LOW];
        low[17] = 1;
        let mut high = [0; FORECAST_HEADS_HIGH];
        high[5] = 2;
        let mut low_data = vec![0; 3 * FORECAST_BYTES_PER_HEAD];
        let mut high_data = low_data.clone();
        low_data[2 * FORECAST_BYTES_PER_HEAD..2 * FORECAST_BYTES_PER_HEAD + 3]
            .copy_from_slice(&[1, 2, 3]);
        let last = FORECAST_BYTES_PER_HEAD + (FORECAST_DAYS as usize - 1) * 3;
        high_data[last..last + 3].copy_from_slice(&[4, 5, 6]);
        let fc = WeatherForecast::from_parts(low, low_data, high, high_data);
        assert_eq!(
            fc.values_from_bank(ForecastBank::Standard, 105, 2160),
            Some([1, 2, 3])
        );
        assert_eq!(
            fc.values_from_bank(ForecastBank::Extended, 17, 4319),
            Some([4, 5, 6])
        );
        assert_eq!(ForecastBank::for_region(99), ForecastBank::Standard);
        assert_eq!(ForecastBank::for_region(100), ForecastBank::Extended);
    }

    #[test]
    fn forecast_values_out_of_range_region_is_none() {
        let fc = synth_forecast();
        assert_eq!(fc.values(300, 0), None);
    }

    #[test]
    fn real_forecast_reads_the_shipped_base_cell() {
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let fc = load_weather_forecast(&root).expect("forecast loads");
        assert_eq!(fc.values(0, 0), Some([1, 2, 255]));
    }

    #[test]
    fn an_interior_dat_names_its_areas_under_its_root() {
        let area = dir(b"ev10", dir(b"suny", weather_chunk(b"0000", 0x20)));
        let effects = dir(b"effe", dir(b"lmp0", Vec::new()));
        let sets = collect_interior_area_sets(&dir(b"r_1s", [area, effects].concat()));
        let ev10 = crate::mzb::area_resource_id_from_dir_name(b"ev10");
        assert_eq!(sets.len(), 1);
        assert_eq!(
            sets[&ev10][b"suny"].outdoor[0].fog_landscape[0],
            0x20 as f32 / 255.0
        );
    }
}
