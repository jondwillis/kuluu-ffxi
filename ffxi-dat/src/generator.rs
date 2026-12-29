use crate::particle_gen::{
    selects_specular_element_class, DrawDistanceBand, KeyFrameCurve, GENERATOR_HEADER_LEN,
    GEN_FLAGS_OFFSET, GEN_FLAG_AUTO_RUN, GEN_FLAG_CONTINUOUS, LINKED_DATA_SOUND, OPCODE_END,
    OPCODE_STANDARD_SETUP, SEC2_OPCODE_POSITION_X_TRACK, SEC2_OPCODE_POSITION_Z_TRACK,
    SEC3_OPCODE_DRAW_DISTANCE, SEC3_OPCODE_DRAW_DISTANCE_BAND, SEC3_OPCODE_POSITION_X_APPLIER,
    SEC3_OPCODE_POSITION_Z_APPLIER, SEC3_OPCODE_WEATHER_WEIGHT, SIZE_WORDS_MASK,
};
use crate::{DatError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Generator {
    pub name: [u8; 4],

    pub effect_type: u8,

    pub id: [u8; 4],
}

impl Generator {
    pub fn is_sound(&self) -> bool {
        self.effect_type == LINKED_DATA_SOUND
    }

    pub fn parse(name: [u8; 4], body: &[u8]) -> Result<Option<Self>> {
        if body.len() < GENERATOR_HEADER_LEN {
            return Err(DatError::TruncatedChunk {
                offset: 0,
                needed: GENERATOR_HEADER_LEN,
                available: body.len(),
            });
        }
        let creation_offset = u32_le(body, 0x74) as usize;
        let tick_offset = u32_le(body, 0x78) as usize;

        if creation_offset < 16 || creation_offset - 16 >= body.len() {
            return Ok(None);
        }
        let creation_start = creation_offset - 16;
        let creation_end = if tick_offset >= 16 && tick_offset - 16 <= body.len() {
            tick_offset - 16
        } else {
            body.len()
        };

        // research/XIClient CYyGenerator.cpp CYyGenerator::FindFirst: the setup section shares
        // the 5-bit size field of every other generator script section.
        let mut cursor = creation_start;
        while cursor + 4 <= creation_end {
            let data_type = body[cursor];
            let size_words = (body[cursor + 1] & SIZE_WORDS_MASK) as usize;
            let advance = size_words.saturating_mul(4);
            if data_type == OPCODE_END {
                break;
            }
            if data_type == OPCODE_STANDARD_SETUP && advance >= 32 && cursor + 4 + 32 <= body.len()
            {
                let payload = cursor + 4;
                let id = [
                    body[payload + 8],
                    body[payload + 9],
                    body[payload + 10],
                    body[payload + 11],
                ];
                let effect_type = body[payload + 29];
                return Ok(Some(Self {
                    name,
                    effect_type,
                    id,
                }));
            }

            if advance == 0 {
                break;
            }
            cursor = cursor.saturating_add(advance);
        }
        Ok(None)
    }
}

/// The section 3 updaters of a point light that scale its theta: the fade by camera distance of
/// 0x2E and 0x48
/// (docs/shadow-map-cell-light-fade-rules-static-read-implement-084c-w715-20261226.json,
/// `point_light_fade`), and the weather weight of 0x50
/// (docs/charts/world-render-weather-change.md#zone-lights-of-a-weather).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PointLightFade {
    /// Full up to the first distance, none from the second on.
    pub near_far: Option<[f32; 2]>,
    pub band: Option<DrawDistanceBand>,
    /// Theta takes the weight of the weather that owns the generator.
    pub weather_weighted: bool,
}

impl PointLightFade {
    /// The theta factor at `distance` from the camera.
    pub fn factor(&self, distance: f32) -> f32 {
        let near_far = self.near_far.map_or(1.0, |[near, far]| {
            if distance < near {
                1.0
            } else if distance >= far {
                0.0
            } else {
                (far - distance) / (far - near)
            }
        });
        near_far * self.band.map_or(1.0, |band| band.alpha(distance))
    }
}

/// A key-frame track by name, with the sampler its initializer selects.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointLightTrack {
    pub id: [u8; 4],
    pub curve: KeyFrameCurve,
}

/// The tracks of a light that one element carries. They run over the element's life, not over
/// the time of day (docs/zone-light-life-track-static-read-implement-d433-w336-20261228.json).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointLightLife {
    /// Initializer 0x7C with updater 0x5B.
    pub theta: Option<PointLightTrack>,
    /// Initializer 0x7D with updater 0x5C.
    pub range: Option<PointLightTrack>,
    /// x, y and z offsets from `base_position`, in DAT axes: initializers 0x21..0x23 with
    /// updaters 0x0F..0x11 (docs/zone-light-position-track-static-read-20261228.json).
    pub position: [Option<PointLightTrack>; 3],
    /// Initializers 0x2A..0x2C with updaters 0x18..0x1A: the red, green and blue colour bytes
    /// over the life, as fractions of 255 (docs/charts/world-render-zone-light-tracks.md).
    pub color: [Option<PointLightTrack>; 3],
    /// Initializer 0x80 with updater 0x5D: the theta multiplier. Its first key keeps the value
    /// in the file.
    pub theta_multiplier: Option<PointLightTrack>,
    /// The element's life in routine frames.
    pub frames: f32,
    /// Routine frames from the start of one element to the start of the next. None for a
    /// generator that emits once for each start.
    pub repeat: Option<f32>,
}

/// What the element of a light takes from the element that it was born from
/// (docs/zone-light-start-rule-static-read-implement-2d89-w28-20261228.json).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PointLightParent {
    /// Initializer 0x45.
    pub position: bool,
    /// Initializer 0x48.
    pub color: bool,
    /// Initializer 0x7E.
    pub theta: bool,
    /// Initializer 0x7F.
    pub range: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointLightDef {
    pub range: f32,
    pub attenuation: f32,
    pub theta_multiplier: f32,
    pub theta_track: Option<[u8; 4]>,
    pub color: [f32; 4],
    /// Red, green and blue time-of-day tracks: initializers 0x60..0x62, kept only for the
    /// channels whose section-3 ClockValueUpdater 0x3C..0x3E is present.
    pub color_tracks: [Option<[u8; 4]>; 3],
    pub base_position: [f32; 3],
    /// The authored colour, before `color` is darkened for a light that starts with no theta.
    pub authored_color: [f32; 4],
    /// The 0x58 range and theta, and the multipliers a light starts with. `range` is
    /// `base_range * range_multiplier`; scheduler stages 0x70 and 0x6F move the multipliers.
    pub base_range: f32,
    pub base_theta: f32,
    pub range_multiplier: f32,
    pub fade: PointLightFade,
    /// Set when a track runs over the element's life.
    pub life: Option<PointLightLife>,
    /// The light runs from the load of its file. Without this a stage or another light must
    /// start it, and its `color` is black.
    pub auto_run: bool,
    /// Section 4 0x01: the generator that takes over when an element's life ends.
    pub expiry_child: Option<[u8; 4]>,
    pub parent: PointLightParent,
}

// research/xim ParticleGeneratorAttachment.kt updateAssociatedPosition — the StandardParticleSetup
// attachment nibble (body[0] & 0x0F) selects how the generator's particles are
// placed: 0xE = Sun (getSunPosition + camera), 0xF = Moon, 0x0 = None (clouds,
// camera-follow when cfg bit 0x0004 is set; Particle.kt updateAssociatedPosition). The linked DAT
// id at setup+8 is the model the generator instances; linked_type at setup+29 is
// the linked-data class (0x0B StaticMesh-particle, etc.).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CloudGeneratorDef {
    pub name: [u8; 4],
    pub attach: u8,
    pub follow_camera: bool,
    pub linked_id: [u8; 4],
    pub linked_type: u8,
    pub base_position: [f32; 3],
    // research/xim ParticleGeneratorParser.kt setup opcode 0x0F initial scale. The
    // weat/<type>/ canopy mesh is authored small (clod ~120u half-width); the sky
    // dome size comes from this scale, so dropping it leaves a slab at the camera.
    pub scale: [f32; 3],

    // research/xim ParticleUpdaters.kt TextureCoordinateUpdater: section-3 opcodes 0x27
    // (U) / 0x28 (V) carry the per-frame UV-translate velocity that scrolls the cloud
    // texture for wind. [0,0] = static (e.g. fine weather ships no scroll).
    pub uv_scroll: [f32; 2],

    // research/xim ParticleGeneratorParser.kt sec2Handler the setup-section "ToD Color"
    // KeyFrameValueSetup opcodes 0x60/0x61/0x62/0x63 (R/G/B/A; the 0x3C-0x3F
    // ClockValueUpdaters at runtime) and 0x6D-0x70 "ToD Specular Color" (the
    // 0x4A-0x4D sun-specular updaters). KeyFrameValueSetup.read (ParticleInitializers.kt
    // :481-489) is expect32(0) then nextDatId — so the 0x19 keyframe DAT-id sits at
    // payload+4. kcr1/kcg1/kcb1 drive cloud/sky RGB, ksr1/ksg1/ksb1 the sun; sampled
    // at the full-day fraction (ParticleUpdaters.kt ClockValueUpdater).
    pub color_r_track: Option<[u8; 4]>,
    pub color_g_track: Option<[u8; 4]>,
    pub color_b_track: Option<[u8; 4]>,
    pub alpha_mult_track: Option<[u8; 4]>,

    // research/XIClient CMoElem.cpp CMoElem::PrepDX — the element flags word gates fog per
    // generator, not per layer class: bit set -> D3DRS_FOGENABLE false, else linear fog
    // from the area record. Measured over ROM/0/115.DAT + ROM/0/125.DAT: cld1 and the
    // sun/star/moon meshes clear fog, while the overcast cld2 haze sheet (clod/mist/thdr)
    // and rain's ~4cl keep it.
    pub fog_enabled: bool,
}

impl Generator {
    const ATTACH_NIBBLE_MASK: u8 = 0x0F;
    const ATTACH_NONE: u8 = 0x0;
    const ATTACH_SUN: u8 = 0xE;
    // research/XIClient CYyGenerator.cpp HandleOne `elem->field_10C = pos[1]` — the CMoElem
    // render-state word is the u32 at 0x01-setup payload+0, whose low half is the config
    // bits this parser already read as a u16.
    const ELEM_FLAG_FOLLOW_CAMERA: u32 = 0x0000_0004;
    const ELEM_FLAG_NO_FOG: u32 = 0x0200_0000;

    // research/xim EnvironmentManager.kt updateWeatherEffects weat/<type>/ cld1/cld2/sun1 0x05
    // generators. Mirrors dat-cloud-probe parse_setup: the StandardParticleSetup
    // (sec1 op 0x01) carries the config word (camFollow bit), the linked model id
    // and the base position; the chunk-body attachment nibble is body[0] & 0x0F.
    pub fn parse_cloud_generator(name: [u8; 4], body: &[u8]) -> Result<Option<CloudGeneratorDef>> {
        if body.len() < GENERATOR_HEADER_LEN {
            return Err(DatError::TruncatedChunk {
                offset: 0,
                needed: GENERATOR_HEADER_LEN,
                available: body.len(),
            });
        }
        let attach = body[0] & Self::ATTACH_NIBBLE_MASK;
        let creation_offset = u32_le(body, 0x74) as usize;
        if creation_offset < 16 || creation_offset - 16 >= body.len() {
            return Ok(None);
        }
        let mut cursor = creation_offset - 16;
        let mut setup: Option<CloudGeneratorDef> = None;
        let mut color_r_track = None;
        let mut color_g_track = None;
        let mut color_b_track = None;
        let mut alpha_mult_track = None;
        let mut scale = [1.0f32; 3];
        while cursor + 4 <= body.len() {
            let opcode = body[cursor];
            if opcode == OPCODE_END {
                break;
            }
            let size_words = (body[cursor + 1] & SIZE_WORDS_MASK) as usize;
            if size_words == 0 {
                break;
            }
            let block_len = size_words * 4;
            let payload = cursor + 4;
            if cursor + block_len > body.len() {
                break;
            }
            match opcode {
                0x01 if payload + 30 <= body.len() => {
                    let elem_flags = u32_le(body, payload);
                    let specular = selects_specular_element_class(
                        body[payload + 29],
                        (elem_flags >> 16) as u16,
                    );
                    setup = Some(CloudGeneratorDef {
                        name,
                        attach,
                        follow_camera: elem_flags & Self::ELEM_FLAG_FOLLOW_CAMERA != 0,
                        fog_enabled: !specular && elem_flags & Self::ELEM_FLAG_NO_FOG == 0,
                        linked_id: [
                            body[payload + 8],
                            body[payload + 9],
                            body[payload + 10],
                            body[payload + 11],
                        ],
                        linked_type: body[payload + 29],
                        base_position: [
                            f32_le(body, payload + 16),
                            f32_le(body, payload + 20),
                            f32_le(body, payload + 24),
                        ],
                        scale: [1.0, 1.0, 1.0],
                        uv_scroll: [0.0, 0.0],
                        color_r_track: None,
                        color_g_track: None,
                        color_b_track: None,
                        alpha_mult_track: None,
                    });
                }
                0x0F if payload + 12 <= body.len() => {
                    scale = [
                        f32_le(body, payload),
                        f32_le(body, payload + 4),
                        f32_le(body, payload + 8),
                    ];
                }
                // ToD Color setup (0x60-0x63) and ToD Specular Color setup (0x6D-0x70):
                // KeyFrameValueSetup stores the 0x19 keyframe DAT-id at payload+4.
                0x60 | 0x6D if payload + 8 <= body.len() => {
                    color_r_track = clock_track_id(body, payload + 4)
                }
                0x61 | 0x6E if payload + 8 <= body.len() => {
                    color_g_track = clock_track_id(body, payload + 4)
                }
                0x62 | 0x6F if payload + 8 <= body.len() => {
                    color_b_track = clock_track_id(body, payload + 4)
                }
                0x63 | 0x70 if payload + 8 <= body.len() => {
                    alpha_mult_track = clock_track_id(body, payload + 4)
                }
                _ => {}
            }
            cursor += block_len;
        }

        // Section 3 (offset at body[0x78], the same sectionHeader+offset-16 convention
        // as the setup section): the per-frame updaters. 0x27/0x28 TextureCoordinateUpdater
        // each read one f32 UV-translate velocity (research/xim ParticleUpdaters.kt).
        let mut uv_scroll = [0.0f32; 2];
        let sec3 = u32_le(body, 0x78) as usize;
        if sec3 >= 16 && sec3 - 16 < body.len() {
            let mut cursor = sec3 - 16;
            while cursor + 4 <= body.len() {
                let opcode = body[cursor];
                if opcode == OPCODE_END {
                    break;
                }
                let size_words = (body[cursor + 1] & SIZE_WORDS_MASK) as usize;
                if size_words == 0 {
                    break;
                }
                let block_len = size_words * 4;
                let payload = cursor + 4;
                if cursor + block_len > body.len() {
                    break;
                }
                match opcode {
                    0x27 if payload + 4 <= body.len() => uv_scroll[0] = f32_le(body, payload),
                    0x28 if payload + 4 <= body.len() => uv_scroll[1] = f32_le(body, payload),
                    _ => {}
                }
                cursor += block_len;
            }
        }

        Ok(setup.map(|mut def| {
            def.color_r_track = color_r_track;
            def.color_g_track = color_g_track;
            def.color_b_track = color_b_track;
            def.alpha_mult_track = alpha_mult_track;
            def.scale = scale;
            def.uv_scroll = uv_scroll;
            def
        }))
    }
}

fn clock_track_id(b: &[u8], off: usize) -> Option<[u8; 4]> {
    let id = [b[off], b[off + 1], b[off + 2], b[off + 3]];
    (id != [0, 0, 0, 0]).then_some(id)
}

impl CloudGeneratorDef {
    pub fn is_camera_cloud(&self) -> bool {
        self.attach == Generator::ATTACH_NONE
    }
    pub fn is_sun_attached(&self) -> bool {
        self.attach == Generator::ATTACH_SUN
    }
}

// A particle-emitting generator (effect_type 0x0B). research/xim ParticleGeneratorParser.kt
// Sec2: the 0x01 StandardParticleSetup carries the billboard flag, base position and the
// billboard-mesh id; 0x0F is the initial scale; 0x16 the particle color. A faithful render
// needs all of these — the raw D3M is a unit quad with overbright-white vertex colour, so
// without scale/colour/billboard it renders as a giant white slab.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParticleEmitter {
    pub mesh_id: [u8; 4],
    pub base_position: [f32; 3],
    pub scale: [f32; 3],
    pub color: [f32; 4],
    pub camera_billboard: bool,
}

impl Generator {
    const LINKED_DATA_PARTICLE: u8 = 0x0B;
    const BILLBOARD_XYZ: u16 = 0x0001;

    /// No opcode sink here on purpose: this walks the very section 2 that
    /// `ParticleGeneratorDef::parse_reporting` decodes in full, reading only the mesh/position/
    /// scale/tint a billboard emitter needs. Its misses are that narrow intent, not coverage
    /// gaps, and counting them would double every initializer block in the stream.
    pub fn parse_particle_emitter(body: &[u8]) -> Result<Option<ParticleEmitter>> {
        if body.len() < GENERATOR_HEADER_LEN {
            return Err(DatError::TruncatedChunk {
                offset: 0,
                needed: GENERATOR_HEADER_LEN,
                available: body.len(),
            });
        }
        let creation_offset = u32_le(body, 0x74) as usize;
        if creation_offset < 16 || creation_offset - 16 >= body.len() {
            return Ok(None);
        }
        let mut cursor = creation_offset - 16;

        let mut mesh_id = [0u8; 4];
        let mut base_position = [0.0f32; 3];
        let mut scale = [1.0f32; 3];
        let mut color = [1.0f32; 4];
        let mut camera_billboard = false;
        let mut is_particle = false;

        while cursor + 4 <= body.len() {
            let opcode = body[cursor];
            if opcode == OPCODE_END {
                break;
            }
            let size_words = (body[cursor + 1] & SIZE_WORDS_MASK) as usize;
            if size_words == 0 {
                break;
            }
            let block_len = size_words * 4;
            let payload = cursor + 4;
            if cursor + block_len > body.len() {
                break;
            }
            match opcode {
                0x01 if payload + 30 <= body.len() => {
                    let bb = u16::from_le_bytes([body[payload], body[payload + 1]]);
                    camera_billboard = bb & Self::BILLBOARD_XYZ != 0;
                    mesh_id = [
                        body[payload + 8],
                        body[payload + 9],
                        body[payload + 10],
                        body[payload + 11],
                    ];
                    base_position = [
                        f32_le(body, payload + 16),
                        f32_le(body, payload + 20),
                        f32_le(body, payload + 24),
                    ];
                    is_particle = body[payload + 29] == Self::LINKED_DATA_PARTICLE;
                }
                0x0F if payload + 12 <= body.len() => {
                    scale = [
                        f32_le(body, payload),
                        f32_le(body, payload + 4),
                        f32_le(body, payload + 8),
                    ];
                }
                0x16 if payload + 4 <= body.len() => {
                    color = [
                        body[payload] as f32 / 255.0,
                        body[payload + 1] as f32 / 255.0,
                        body[payload + 2] as f32 / 255.0,
                        body[payload + 3] as f32 / 255.0,
                    ];
                }
                _ => {}
            }
            cursor += block_len;
        }

        if !is_particle {
            return Ok(None);
        }
        Ok(Some(ParticleEmitter {
            mesh_id,
            base_position,
            scale,
            color,
            camera_billboard,
        }))
    }
}

// A generator whose linked data (type 0x0B) names a full zone MMB model rather
// than a D3M billboard — FFXI uses this for positioned scrolling water sheets
// (Port Windurst harbor "sea1"/"sea2" -> tshimonosea1/2), the broad canal/harbor
// water that is NOT in the MZB object-placement list. 0x0B is shared with
// particle-billboard emitters (parse_particle_emitter); the discriminator is
// that the linked name resolves to an MMB zone-mesh, which the caller checks via
// resolve_mmb_indices. research/xim ParticleGeneratorParser sec1 0x01
// StandardParticleSetup: linked model name (8 bytes) at payload+8, base_position
// at payload+16, linked_type at payload+29; 0x16 carries the RGBA tint
// (0x80-identity — alpha < 0x80 = translucent water, see MODEL_TINT_IDENTITY);
// section-3 0x27/0x28 carry the per-layer UV-scroll.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelSpawnDef {
    pub model_name: [u8; 8],
    pub base_position: [f32; 3],
    // research/xim ParticleGeneratorParser.kt sec2Handler,176 — section-1 0x09
    // RotationInitializer / 0x0F ScaleInitializer, each a Vector3f. The broad
    // sea sheets are tiny tiles (lowsea AABB ±1.4) blown up by the generator
    // scale (e.g. 500³), so dropping these renders the sea as a speck.
    pub rotation: [f32; 3],
    pub scale: [f32; 3],
    pub tint: [f32; 4],
    pub uv_scroll: [f32; 2],
}

impl ModelSpawnDef {
    pub fn model_name_str(&self) -> &str {
        let end = self
            .model_name
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(self.model_name.len());
        std::str::from_utf8(&self.model_name[..end]).unwrap_or("")
    }
}

// FFXI effect colors are 0x80-identity, not 0xFF: research/xim
// MeshBuffers.kt `ByteColor.half = (0x80,0x80,0x80,0x80)` is "opaque
// neutral" (alpha25/50/75 = 0x20/0x40/0x60), matching the /128 vertex-colour
// convention. Every static generator ships 0x80 tints (sun/moon/stars), so a
// /255 scale rendered all model-spawn sheets at half brightness and opacity.
const MODEL_TINT_IDENTITY: f32 = 128.0;

impl Generator {
    // The linked model / billboard class. 0x0B covers both a full MMB zone-mesh
    // (sea water sheets) and D3M particle billboards; the caller disambiguates by
    // whether model_name resolves to an MMB chunk.
    const LINKED_DATA_MODEL: u8 = 0x0B;

    pub fn parse_model_spawn(body: &[u8]) -> Result<Option<ModelSpawnDef>> {
        if body.len() < GENERATOR_HEADER_LEN {
            return Err(DatError::TruncatedChunk {
                offset: 0,
                needed: GENERATOR_HEADER_LEN,
                available: body.len(),
            });
        }
        let creation_offset = u32_le(body, 0x74) as usize;
        if creation_offset < 16 || creation_offset - 16 >= body.len() {
            return Ok(None);
        }
        let mut cursor = creation_offset - 16;

        let mut is_model = false;
        let mut model_name = [0u8; 8];
        let mut base_position = [0.0f32; 3];
        let mut rotation = [0.0f32; 3];
        let mut scale = [1.0f32; 3];
        let mut tint = [1.0f32; 4];

        while cursor + 4 <= body.len() {
            let opcode = body[cursor];
            if opcode == OPCODE_END {
                break;
            }
            let size_words = (body[cursor + 1] & SIZE_WORDS_MASK) as usize;
            if size_words == 0 {
                break;
            }
            let block_len = size_words * 4;
            let payload = cursor + 4;
            if cursor + block_len > body.len() {
                break;
            }
            match opcode {
                0x01 if payload + 30 <= body.len() => {
                    model_name.copy_from_slice(&body[payload + 8..payload + 16]);
                    base_position = [
                        f32_le(body, payload + 16),
                        f32_le(body, payload + 20),
                        f32_le(body, payload + 24),
                    ];
                    is_model = body[payload + 29] == Self::LINKED_DATA_MODEL;
                }
                0x09 if payload + 12 <= body.len() => {
                    rotation = [
                        f32_le(body, payload),
                        f32_le(body, payload + 4),
                        f32_le(body, payload + 8),
                    ];
                }
                0x0F if payload + 12 <= body.len() => {
                    scale = [
                        f32_le(body, payload),
                        f32_le(body, payload + 4),
                        f32_le(body, payload + 8),
                    ];
                }
                0x16 if payload + 4 <= body.len() => {
                    tint = [
                        body[payload] as f32 / MODEL_TINT_IDENTITY,
                        body[payload + 1] as f32 / MODEL_TINT_IDENTITY,
                        body[payload + 2] as f32 / MODEL_TINT_IDENTITY,
                        body[payload + 3] as f32 / MODEL_TINT_IDENTITY,
                    ];
                }
                _ => {}
            }
            cursor += block_len;
        }

        if !is_model {
            return Ok(None);
        }

        // Section 3 (body[0x78]) — the per-frame TextureCoordinateUpdater velocity
        // that scrolls the water texture (same walk as parse_cloud_generator).
        let mut uv_scroll = [0.0f32; 2];
        let sec3 = u32_le(body, 0x78) as usize;
        if sec3 >= 16 && sec3 - 16 < body.len() {
            let mut cursor = sec3 - 16;
            while cursor + 4 <= body.len() {
                let opcode = body[cursor];
                if opcode == OPCODE_END {
                    break;
                }
                let size_words = (body[cursor + 1] & SIZE_WORDS_MASK) as usize;
                if size_words == 0 {
                    break;
                }
                let block_len = size_words * 4;
                let payload = cursor + 4;
                if cursor + block_len > body.len() {
                    break;
                }
                match opcode {
                    0x27 if payload + 4 <= body.len() => uv_scroll[0] = f32_le(body, payload),
                    0x28 if payload + 4 <= body.len() => uv_scroll[1] = f32_le(body, payload),
                    _ => {}
                }
                cursor += block_len;
            }
        }

        Ok(Some(ModelSpawnDef {
            model_name,
            base_position,
            rotation,
            scale,
            tint,
            uv_scroll,
        }))
    }
}

// FFXiMain.dll retail-2026-09 RVA 0x178530 UpdateLight: RGB bytes / 128;
// RVA 0x56400 OnDraw passes authored range and theta, and InitLight at RVA
// 0x178610 zeroes the constant and linear attenuation coefficients.
const POINT_LIGHT_COLOR_SCALE: f32 = 1.0 / 128.0;
const POINT_LIGHT_THETA_TRACK_SETUP: u8 = 0x6C;
const POINT_LIGHT_THETA_CLOCK_UPDATE: u8 = 0x49;
const POINT_LIGHT_THETA_LIFE_TRACK_SETUP: u8 = 0x7C;
const POINT_LIGHT_THETA_LIFE_UPDATE: u8 = 0x5B;
const POINT_LIGHT_RANGE_LIFE_TRACK_SETUP: u8 = 0x7D;
const POINT_LIGHT_RANGE_LIFE_UPDATE: u8 = 0x5C;
const POINT_LIGHT_RED_LIFE_TRACK_SETUP: u8 = 0x2A;
const POINT_LIGHT_BLUE_LIFE_TRACK_SETUP: u8 = 0x2C;
const POINT_LIGHT_RED_LIFE_UPDATE: u8 = 0x18;
const POINT_LIGHT_BLUE_LIFE_UPDATE: u8 = 0x1A;
const POINT_LIGHT_MULTIPLIER_LIFE_TRACK_SETUP: u8 = 0x80;
const POINT_LIGHT_MULTIPLIER_LIFE_UPDATE: u8 = 0x5D;
const POINT_LIGHT_PARENT_POSITION: u8 = 0x45;
const POINT_LIGHT_PARENT_COLOR: u8 = 0x48;
const POINT_LIGHT_PARENT_THETA: u8 = 0x7E;
const POINT_LIGHT_PARENT_RANGE: u8 = 0x7F;
const EXPIRY_CHILD: u8 = 0x01;
const EXPIRY_OPS_OFFSET: usize = 0x7C;
/// The header's emission period, stored one frame short.
const EMISSION_PERIOD_OFFSET: usize = 0x66;
const POINT_LIGHT_RED_TRACK_SETUP: u8 = 0x60;
const POINT_LIGHT_BLUE_TRACK_SETUP: u8 = 0x62;
const POINT_LIGHT_RED_CLOCK_UPDATE: u8 = 0x3C;
const POINT_LIGHT_BLUE_CLOCK_UPDATE: u8 = 0x3E;

impl Generator {
    const LINKED_DATA_POINT_LIGHT: u8 = 0x47;

    pub fn parse_point_light(body: &[u8]) -> Result<Option<PointLightDef>> {
        if body.len() < GENERATOR_HEADER_LEN {
            return Err(DatError::TruncatedChunk {
                offset: 0,
                needed: GENERATOR_HEADER_LEN,
                available: body.len(),
            });
        }
        let creation_offset = u32_le(body, 0x74) as usize;
        if creation_offset < 16 || creation_offset - 16 >= body.len() {
            return Ok(None);
        }
        let mut cursor = creation_offset - 16;

        let mut is_point_light = false;
        let mut base_position = [0.0f32; 3];
        let mut color = [1.0f32; 4];

        let mut theta_track = None;
        let mut color_tracks = [None; 3];
        let mut color_driven = [false; 3];
        let mut life_frames = 0i16;
        let mut theta_life_track = None;
        let mut range_life_track = None;
        let mut position_life_tracks = [None; 3];
        let mut color_life_tracks = [None; 3];
        let mut multiplier_life_track = None;
        let mut parent = PointLightParent::default();
        let mut params: Option<(f32, f32, f32, f32)> = None;

        while cursor + 4 <= body.len() {
            let opcode = body[cursor];
            if opcode == OPCODE_END {
                break;
            }
            let size_words = (body[cursor + 1] & SIZE_WORDS_MASK) as usize;
            if size_words == 0 {
                break;
            }
            let block_len = size_words * 4;
            let payload = cursor + 4;
            if cursor + block_len > body.len() {
                break;
            }
            match opcode {
                0x01 => {
                    if payload + 28 <= body.len() {
                        base_position = [
                            f32_le(body, payload + 16),
                            f32_le(body, payload + 20),
                            f32_le(body, payload + 24),
                        ];
                    }
                    if payload + 30 <= body.len() {
                        is_point_light = body[payload + 29] == Self::LINKED_DATA_POINT_LIGHT;
                    }
                    if payload + 32 <= body.len() {
                        life_frames = i16::from_le_bytes([body[payload + 30], body[payload + 31]]);
                    }
                }
                0x16 => {
                    if payload + 4 <= body.len() {
                        color = [
                            body[payload] as f32 * POINT_LIGHT_COLOR_SCALE,
                            body[payload + 1] as f32 * POINT_LIGHT_COLOR_SCALE,
                            body[payload + 2] as f32 * POINT_LIGHT_COLOR_SCALE,
                            body[payload + 3] as f32 / 255.0,
                        ];
                    }
                }
                0x58 if payload + 16 <= body.len() => {
                    params = Some((
                        f32_le(body, payload),
                        f32_le(body, payload + 4),
                        1.0 + f32_le(body, payload + 8),
                        1.0 + f32_le(body, payload + 12),
                    ));
                }
                POINT_LIGHT_THETA_TRACK_SETUP if payload + 12 <= cursor + block_len => {
                    theta_track = clock_track_id(body, payload + 4);
                }
                POINT_LIGHT_THETA_LIFE_TRACK_SETUP if payload + 12 <= cursor + block_len => {
                    theta_life_track = life_track(body, payload);
                }
                POINT_LIGHT_RANGE_LIFE_TRACK_SETUP if payload + 12 <= cursor + block_len => {
                    range_life_track = life_track(body, payload);
                }
                POINT_LIGHT_RED_LIFE_TRACK_SETUP..=POINT_LIGHT_BLUE_LIFE_TRACK_SETUP
                    if payload + 12 <= cursor + block_len =>
                {
                    color_life_tracks[usize::from(opcode - POINT_LIGHT_RED_LIFE_TRACK_SETUP)] =
                        life_track(body, payload);
                }
                POINT_LIGHT_MULTIPLIER_LIFE_TRACK_SETUP if payload + 12 <= cursor + block_len => {
                    multiplier_life_track = life_track(body, payload);
                }
                POINT_LIGHT_PARENT_POSITION => parent.position = true,
                POINT_LIGHT_PARENT_COLOR => parent.color = true,
                POINT_LIGHT_PARENT_THETA => parent.theta = true,
                POINT_LIGHT_PARENT_RANGE => parent.range = true,
                SEC2_OPCODE_POSITION_X_TRACK..=SEC2_OPCODE_POSITION_Z_TRACK
                    if payload + 12 <= cursor + block_len =>
                {
                    position_life_tracks[usize::from(opcode - SEC2_OPCODE_POSITION_X_TRACK)] =
                        life_track(body, payload);
                }
                POINT_LIGHT_RED_TRACK_SETUP..=POINT_LIGHT_BLUE_TRACK_SETUP
                    if payload + 8 <= cursor + block_len =>
                {
                    color_tracks[(opcode - POINT_LIGHT_RED_TRACK_SETUP) as usize] =
                        clock_track_id(body, payload + 4);
                }
                _ => {}
            }
            cursor += block_len;
        }

        if !is_point_light {
            return Ok(None);
        }
        let Some((range, theta, range_mult, theta_mult)) = params else {
            return Ok(None);
        };
        let mut clock_driven = false;
        let mut theta_life_driven = false;
        let mut range_life_driven = false;
        let mut position_driven = [false; 3];
        let mut color_life_driven = [false; 3];
        let mut multiplier_life_driven = false;
        let mut fade = PointLightFade::default();
        let tick_offset = u32_le(body, 0x78) as usize;
        if tick_offset >= 16 {
            let mut cursor = tick_offset - 16;
            while cursor + 4 <= body.len() {
                let opcode = body[cursor];
                let len = (body[cursor + 1] & SIZE_WORDS_MASK) as usize * 4;
                if opcode == OPCODE_END || len == 0 || cursor + len > body.len() {
                    break;
                }
                clock_driven |= opcode == POINT_LIGHT_THETA_CLOCK_UPDATE;
                theta_life_driven |= opcode == POINT_LIGHT_THETA_LIFE_UPDATE;
                range_life_driven |= opcode == POINT_LIGHT_RANGE_LIFE_UPDATE;
                multiplier_life_driven |= opcode == POINT_LIGHT_MULTIPLIER_LIFE_UPDATE;
                if (POINT_LIGHT_RED_LIFE_UPDATE..=POINT_LIGHT_BLUE_LIFE_UPDATE).contains(&opcode) {
                    color_life_driven[usize::from(opcode - POINT_LIGHT_RED_LIFE_UPDATE)] = true;
                }
                if (SEC3_OPCODE_POSITION_X_APPLIER..=SEC3_OPCODE_POSITION_Z_APPLIER)
                    .contains(&opcode)
                {
                    position_driven[usize::from(opcode - SEC3_OPCODE_POSITION_X_APPLIER)] = true;
                }
                fade.weather_weighted |= opcode == SEC3_OPCODE_WEATHER_WEIGHT;
                let payload = cursor + 4;
                let payload_len = len - 4;
                if opcode == SEC3_OPCODE_DRAW_DISTANCE && payload_len >= 8 {
                    fade.near_far = Some([f32_le(body, payload), f32_le(body, payload + 4)]);
                }
                if opcode == SEC3_OPCODE_DRAW_DISTANCE_BAND && payload_len >= 16 {
                    fade.band = Some(DrawDistanceBand::read(body, payload));
                }
                if (POINT_LIGHT_RED_CLOCK_UPDATE..=POINT_LIGHT_BLUE_CLOCK_UPDATE).contains(&opcode)
                {
                    color_driven[(opcode - POINT_LIGHT_RED_CLOCK_UPDATE) as usize] = true;
                }
                cursor += len;
            }
        }
        let flags = u32_le(body, GEN_FLAGS_OFFSET);
        let auto_run = flags & GEN_FLAG_AUTO_RUN != 0;
        let frames = f32::from(life_frames);
        // A continuous generator holds one element and ignores its emission period.
        let repeat = if flags & GEN_FLAG_CONTINUOUS != 0 {
            Some(frames)
        } else {
            let period = [
                body[EMISSION_PERIOD_OFFSET],
                body[EMISSION_PERIOD_OFFSET + 1],
            ];
            auto_run.then(|| f32::from(u16::from_le_bytes(period)) + 1.0)
        };
        let tracks = PointLightLife {
            theta: theta_life_track.filter(|_| theta_life_driven),
            range: range_life_track.filter(|_| range_life_driven),
            position: std::array::from_fn(|i| {
                position_life_tracks[i].filter(|_| position_driven[i])
            }),
            color: std::array::from_fn(|i| color_life_tracks[i].filter(|_| color_life_driven[i])),
            theta_multiplier: multiplier_life_track.filter(|_| multiplier_life_driven),
            frames,
            repeat,
        };
        // The progress of an element with life 0 stays 0, so its tracks hold the authored values.
        let life = (life_frames > 0 && tracks.any()).then_some(tracks);
        let authored_color = color;
        let denom = (theta.max(0.0) * theta_mult).max(0.0);
        let attenuation = if denom > 0.0 { 1.0 / denom } else { 1.0 };
        let theta_track = theta_track
            // The life updater comes after the time-of-day one, so its value stays.
            .filter(|_| clock_driven && life.is_none_or(|life| life.theta.is_none()));
        let dark_at_load = !auto_run || (denom <= 0.0 && theta_track.is_none() && life.is_none());
        if dark_at_load {
            color[..3].fill(0.0);
            color_driven = [false; 3];
        }
        Ok(Some(PointLightDef {
            range: range * range_mult,
            attenuation,
            theta_multiplier: theta_mult,
            theta_track,
            color,
            color_tracks: std::array::from_fn(|i| color_tracks[i].filter(|_| color_driven[i])),
            base_position,
            authored_color,
            base_range: range,
            base_theta: theta,
            range_multiplier: range_mult,
            fade,
            life,
            auto_run,
            expiry_child: expiry_child(body),
            parent,
        }))
    }
}

impl PointLightLife {
    fn any(&self) -> bool {
        [self.theta, self.range, self.theta_multiplier]
            .iter()
            .chain(&self.position)
            .chain(&self.color)
            .any(Option::is_some)
    }
}

/// The generator that section 4 0x01 names.
fn expiry_child(body: &[u8]) -> Option<[u8; 4]> {
    let mut cursor = (u32_le(body, EXPIRY_OPS_OFFSET) as usize).checked_sub(16)?;
    while cursor + 4 <= body.len() {
        let opcode = body[cursor];
        let len = usize::from(body[cursor + 1] & SIZE_WORDS_MASK) * 4;
        if opcode == OPCODE_END || len == 0 || cursor + len > body.len() {
            return None;
        }
        if opcode == EXPIRY_CHILD && len >= 12 {
            return body[cursor + 8..cursor + 12].try_into().ok();
        }
        cursor += len;
    }
    None
}

fn life_track(body: &[u8], payload: usize) -> Option<PointLightTrack> {
    Some(PointLightTrack {
        id: clock_track_id(body, payload + 4)?,
        curve: KeyFrameCurve::from_flags(u32_le(body, payload + 8)),
    })
}

#[inline]
fn u32_le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

#[inline]
fn f32_le(b: &[u8], off: usize) -> f32 {
    f32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_body() -> Vec<u8> {
        let mut buf = vec![0u8; 0x80];

        buf[0x74..0x78].copy_from_slice(&(0x80u32 + 16).to_le_bytes());

        buf[0x78..0x7C].copy_from_slice(&(0x80u32 + 16 + 0x30).to_le_bytes());
        buf
    }

    #[test]
    fn parses_sound_generator() {
        let mut body = make_body();

        let mut cmd = vec![0u8; 36];
        cmd[0] = 0x01;
        cmd[1] = 0x09;

        cmd[4 + 8..4 + 12].copy_from_slice(b"snd0");
        cmd[4 + 29] = 0x3D;
        body.extend_from_slice(&cmd);

        body.resize(body.len().max(0x80 + 0x30), 0);

        let g = Generator::parse(*b"gen0", &body).unwrap().unwrap();
        assert_eq!(g.name, *b"gen0");
        assert_eq!(g.id, *b"snd0");
        assert_eq!(g.effect_type, 0x3D);
        assert!(g.is_sound());
    }

    #[test]
    fn non_sound_generator_still_parses() {
        let mut body = make_body();
        let mut cmd = vec![0u8; 36];
        cmd[0] = 0x01;
        cmd[1] = 0x09;
        cmd[4 + 8..4 + 12].copy_from_slice(b"ring");
        cmd[4 + 29] = 0x3B;
        body.extend_from_slice(&cmd);
        body.resize(body.len().max(0x80 + 0x30), 0);

        let g = Generator::parse(*b"gen1", &body).unwrap().unwrap();
        assert!(!g.is_sound());
        assert_eq!(g.effect_type, 0x3B);
    }

    #[test]
    fn parses_particle_emitter() {
        let mut body = make_body();
        // 0x01 StandardParticleSetup: billboard XYZ, mesh id, base position, particle type.
        let mut c1 = vec![0u8; 36];
        c1[0] = 0x01;
        c1[1] = 0x09;
        c1[4] = 0x01; // billboard flag low byte (XYZ)
        c1[4 + 8..4 + 12].copy_from_slice(b"gr  ");
        c1[4 + 20..4 + 24].copy_from_slice(&0.7f32.to_le_bytes()); // base_position.y
        c1[4 + 29] = 0x0B; // particle
        body.extend_from_slice(&c1);
        // 0x0F scale.
        let mut c2 = vec![0u8; 16];
        c2[0] = 0x0F;
        c2[1] = 0x04;
        c2[4..8].copy_from_slice(&0.024f32.to_le_bytes());
        c2[8..12].copy_from_slice(&0.020f32.to_le_bytes());
        body.extend_from_slice(&c2);
        // 0x16 colour.
        let mut c3 = vec![0u8; 8];
        c3[0] = 0x16;
        c3[1] = 0x02;
        c3[4..8].copy_from_slice(&[46, 46, 158, 128]);
        body.extend_from_slice(&c3);

        let e = Generator::parse_particle_emitter(&body).unwrap().unwrap();
        assert_eq!(e.mesh_id, *b"gr  ");
        assert!(e.camera_billboard);
        assert!((e.base_position[1] - 0.7).abs() < 1e-6);
        assert!((e.scale[0] - 0.024).abs() < 1e-6);
        assert!((e.color[2] - 158.0 / 255.0).abs() < 1e-6);
    }

    #[test]
    fn parses_model_spawn_water() {
        // 0x01 setup: 8-byte model name, base position, linked_type 0x0B; then a
        // 0x16 tint (alpha 0x80), 0x09 rotation, 0x0F scale; then section-3
        // 0x27/0x28 UV-scroll. Layout tuned so the creation walk (cursor 0x80)
        // and sec3 walk don't overlap: c1 (36 bytes) + tint (8) + rot (16) +
        // scale (16) + terminator (4) = 0x80..0xD0, so sec3 starts at 0xD0.
        let mut body = make_body();
        body[0x78..0x7C].copy_from_slice(&(0xD0u32 + 16).to_le_bytes());
        let mut c1 = vec![0u8; 36];
        c1[0] = 0x01;
        c1[1] = 0x09; // size_words 9 -> 36 bytes
        c1[4 + 8..4 + 16].copy_from_slice(b"sea1\0\0\0\0");
        c1[4 + 16..4 + 20].copy_from_slice(&(-17.0f32).to_le_bytes());
        c1[4 + 24..4 + 28].copy_from_slice(&166.0f32.to_le_bytes());
        c1[4 + 29] = 0x0B;
        body.extend_from_slice(&c1);
        let mut tint = vec![0u8; 8];
        tint[0] = 0x16;
        tint[1] = 0x02;
        tint[4..8].copy_from_slice(&[0x58, 0x58, 0x58, 0x80]);
        body.extend_from_slice(&tint);
        let mut rot = vec![0u8; 16];
        rot[0] = 0x09;
        rot[1] = 0x04;
        rot[8..12].copy_from_slice(&std::f32::consts::FRAC_PI_6.to_le_bytes());
        body.extend_from_slice(&rot);
        let mut scl = vec![0u8; 16];
        scl[0] = 0x0F;
        scl[1] = 0x04;
        scl[4..8].copy_from_slice(&500.0f32.to_le_bytes());
        scl[8..12].copy_from_slice(&500.0f32.to_le_bytes());
        scl[12..16].copy_from_slice(&500.0f32.to_le_bytes());
        body.extend_from_slice(&scl);
        body.extend_from_slice(&[0u8; 4]); // terminate creation section, pad to 0xB0
        let mut cu = vec![0u8; 8];
        cu[0] = 0x27;
        cu[1] = 0x02;
        cu[4..8].copy_from_slice(&0.0006f32.to_le_bytes());
        body.extend_from_slice(&cu);
        let mut cv = vec![0u8; 8];
        cv[0] = 0x28;
        cv[1] = 0x02;
        cv[4..8].copy_from_slice(&0.0004f32.to_le_bytes());
        body.extend_from_slice(&cv);

        let m = Generator::parse_model_spawn(&body).unwrap().unwrap();
        assert_eq!(m.model_name_str(), "sea1");
        assert!((m.base_position[0] - -17.0).abs() < 1e-6);
        assert!((m.base_position[2] - 166.0).abs() < 1e-6);
        // 0x80 is the identity tint (research/xim MeshBuffers.kt ByteColor.half).
        assert!((m.tint[3] - 1.0).abs() < 1e-6);
        assert!((m.rotation[1] - std::f32::consts::FRAC_PI_6).abs() < 1e-6);
        assert!((m.scale[0] - 500.0).abs() < 1e-6);
        assert!((m.scale[2] - 500.0).abs() < 1e-6);
        assert!((m.uv_scroll[0] - 0.0006).abs() < 1e-9);
        assert!((m.uv_scroll[1] - 0.0004).abs() < 1e-9);
    }

    #[test]
    fn model_spawn_rejects_non_model_linked_type() {
        let mut body = make_body();
        let mut c1 = vec![0u8; 36];
        c1[0] = 0x01;
        c1[1] = 0x09;
        c1[4 + 29] = 0x47; // point light, not a linked model
        body.extend_from_slice(&c1);
        assert!(Generator::parse_model_spawn(&body).unwrap().is_none());
    }

    #[test]
    fn sound_generator_is_not_a_particle_emitter() {
        let mut body = make_body();
        let mut cmd = vec![0u8; 36];
        cmd[0] = 0x01;
        cmd[1] = 0x09;
        cmd[4 + 29] = 0x3D; // sound, not particle
        body.extend_from_slice(&cmd);
        assert!(Generator::parse_particle_emitter(&body).unwrap().is_none());
    }

    #[test]
    fn missing_0x01_returns_none() {
        let body = make_body();

        let g = Generator::parse(*b"empt", &body).unwrap();
        assert!(g.is_none());
    }

    #[test]
    fn setup_walk_advances_past_records_of_sixteen_or_more_dwords() {
        const CREATION_OFFSET: u32 = 0x80 + 16;
        const WIDE_RECORD_WORDS: u8 = 16;
        const WIDE_OPCODE: u8 = 0x02;
        let mut body = vec![0u8; 0x80];
        body[0x74..0x78].copy_from_slice(&CREATION_OFFSET.to_le_bytes());

        push_block(&mut body, WIDE_OPCODE, WIDE_RECORD_WORDS, &[]);
        let mut setup = vec![0u8; 32];
        setup[8..12].copy_from_slice(b"wide");
        setup[29] = LINKED_DATA_SOUND;
        push_block(&mut body, OPCODE_STANDARD_SETUP, WIDE_RECORD_WORDS, &setup);
        push_block(&mut body, OPCODE_END, 0, &[]);

        let g = Generator::parse(*b"gen2", &body).unwrap().unwrap();
        assert_eq!(g.id, *b"wide");
        assert!(g.is_sound());
    }

    #[test]
    fn truncated_header_errors() {
        let body = vec![0u8; 0x40];
        assert!(matches!(
            Generator::parse(*b"shrt", &body),
            Err(DatError::TruncatedChunk { needed: 0x80, .. })
        ));
    }

    fn push_block(buf: &mut Vec<u8>, opcode: u8, size_words: u8, payload: &[u8]) {
        let block_len = size_words as usize * 4;
        let start = buf.len();
        buf.push(opcode);
        buf.push(size_words);
        buf.push(0);
        buf.push(0);
        buf.extend_from_slice(payload);
        buf.resize(start + block_len, 0);
    }

    #[test]
    fn parses_point_light_generator() {
        let mut body = make_body();

        let mut setup = vec![0u8; 32];
        setup[16..20].copy_from_slice(&1.0f32.to_le_bytes());
        setup[20..24].copy_from_slice(&2.0f32.to_le_bytes());
        setup[24..28].copy_from_slice(&3.0f32.to_le_bytes());
        setup[29] = Generator::LINKED_DATA_POINT_LIGHT;
        push_block(&mut body, 0x01, 9, &setup);

        push_block(&mut body, 0x16, 2, &[255, 128, 64, 255]);

        let mut params = Vec::new();
        params.extend_from_slice(&4.0f32.to_le_bytes());
        params.extend_from_slice(&2.0f32.to_le_bytes());
        params.extend_from_slice(&0.0f32.to_le_bytes());
        params.extend_from_slice(&0.0f32.to_le_bytes());
        push_block(&mut body, 0x58, 5, &params);

        body.push(0x00);
        set_flags(&mut body, GEN_FLAG_AUTO_RUN);

        let pl = Generator::parse_point_light(&body).unwrap().unwrap();
        assert_eq!(pl.range, 4.0, "range = range * rangeMult");
        assert_eq!(pl.attenuation, 0.5, "atten = 1/(theta * thetaMult)");
        assert_eq!(pl.base_position, [1.0, 2.0, 3.0]);

        assert_eq!(pl.color[0], 255.0 / 128.0);
        assert_eq!(pl.color[1], 1.0);
        assert_eq!(pl.color[3], 1.0, "alpha is not doubled");
    }

    #[test]
    fn point_light_multipliers_are_additive_offsets() {
        let mut body = make_body();
        let mut setup = vec![0u8; 32];
        setup[29] = Generator::LINKED_DATA_POINT_LIGHT;
        push_block(&mut body, 0x01, 9, &setup);
        push_block(&mut body, 0x16, 2, &[128, 64, 32, 128]);
        let params: Vec<_> = [4.0f32, 2.0, 2.0, 2.0]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        push_block(&mut body, 0x58, 5, &params);
        body.extend([0; 4]);
        set_flags(&mut body, GEN_FLAG_AUTO_RUN);
        let light = Generator::parse_point_light(&body).unwrap().unwrap();
        assert_eq!(light.range, 12.0);
        assert_eq!(light.attenuation, 1.0 / 6.0);
        assert_eq!(light.color[..3], [1.0, 0.5, 0.25]);

        set_flags(&mut body, 0);
        let waiting = Generator::parse_point_light(&body).unwrap().unwrap();
        assert!(!waiting.auto_run);
        assert_eq!(waiting.color[..3], [0.0; 3]);
        assert_eq!(waiting.authored_color, light.authored_color);
    }

    fn set_flags(body: &mut [u8], flags: u32) {
        body[GEN_FLAGS_OFFSET..GEN_FLAGS_OFFSET + 4].copy_from_slice(&flags.to_le_bytes());
    }

    #[test]
    fn point_light_reads_its_camera_distance_fade() {
        let mut body = make_body();
        let mut setup = vec![0u8; 32];
        setup[29] = Generator::LINKED_DATA_POINT_LIGHT;
        push_block(&mut body, 0x01, 9, &setup);
        let params: Vec<_> = [6.0f32, 8.0, 0.0, 0.0]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        push_block(&mut body, 0x58, 5, &params);
        body.extend([0; 4]);
        let plain = Generator::parse_point_light(&body).unwrap().unwrap();
        assert_eq!(plain.fade, PointLightFade::default());
        assert_eq!(plain.fade.factor(1000.0), 1.0);

        let tick_offset = body.len() as u32 + 16;
        body[0x78..0x7C].copy_from_slice(&tick_offset.to_le_bytes());
        let near_far: Vec<_> = [30.0f32, 50.0, 0.0]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        push_block(&mut body, SEC3_OPCODE_DRAW_DISTANCE, 4, &near_far);
        let band: Vec<_> = [10.0f32, 20.0, 60.0, 70.0]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        push_block(&mut body, SEC3_OPCODE_DRAW_DISTANCE_BAND, 6, &band);
        push_block(&mut body, SEC3_OPCODE_WEATHER_WEIGHT, 1, &[]);
        body.extend([0; 4]);
        let fade = Generator::parse_point_light(&body).unwrap().unwrap().fade;
        assert!(fade.weather_weighted);
        assert_eq!(fade.near_far, Some([30.0, 50.0]));
        for (distance, want) in [
            (5.0, 0.0),
            (15.0, 0.5),
            (25.0, 1.0),
            (40.0, 0.5),
            (50.0, 0.0),
        ] {
            assert_eq!(fade.factor(distance), want, "at {distance}");
        }
    }

    // The shape of zone 179 `_evt/tria/p_tu`: range 500, authored theta 0, life 2000 frames.
    fn one_shot_light(theta: f32) -> Vec<u8> {
        life_light(theta, &[])
    }

    fn life_light(theta: f32, more_updaters: &[u8]) -> Vec<u8> {
        let mut body = make_body();
        let mut setup = vec![0u8; 32];
        setup[29] = Generator::LINKED_DATA_POINT_LIGHT;
        setup[30..32].copy_from_slice(&2000u16.to_le_bytes());
        push_block(&mut body, 0x01, 9, &setup);
        push_block(&mut body, 0x16, 2, &[0, 128, 245, 128]);
        let params: Vec<_> = [500.0f32, theta, 0.0, 0.0]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        push_block(&mut body, 0x58, 5, &params);
        body.extend(clock_block(POINT_LIGHT_THETA_LIFE_TRACK_SETUP, b"lipw"));
        body.extend(clock_block(POINT_LIGHT_RANGE_LIFE_TRACK_SETUP, b"ltrg"));
        body.extend(clock_block(SEC2_OPCODE_POSITION_X_TRACK, b"ppp1"));
        body.extend(clock_block(SEC2_OPCODE_POSITION_X_TRACK + 1, b"pppp"));
        body.extend(clock_block(POINT_LIGHT_RED_LIFE_TRACK_SETUP, b"lp1r"));
        body.extend([0; 4]);
        let tick_offset = body.len() as u32 + 16;
        body[0x78..0x7C].copy_from_slice(&tick_offset.to_le_bytes());
        push_block(&mut body, POINT_LIGHT_THETA_LIFE_UPDATE, 1, &[]);
        for &updater in more_updaters {
            push_block(&mut body, updater, 1, &[]);
        }
        body.extend([0; 4]);
        body
    }

    #[test]
    fn a_life_driven_light_keeps_its_track_and_starts_dark() {
        for theta in [0.0, 12.0] {
            let light = Generator::parse_point_light(&one_shot_light(theta))
                .unwrap()
                .unwrap();
            assert_eq!(
                light.life,
                Some(PointLightLife {
                    theta: Some(PointLightTrack {
                        id: *b"lipw",
                        curve: KeyFrameCurve::Linear,
                    }),
                    range: None,
                    position: [None; 3],
                    color: [None; 3],
                    theta_multiplier: None,
                    frames: 2000.0,
                    repeat: None,
                })
            );
            assert!(!light.auto_run);
            assert_eq!(light.theta_track, None);
            assert_eq!(light.color[..3], [0.0; 3]);
            assert_eq!(light.authored_color[..3], [0.0, 1.0, 245.0 / 128.0]);
        }
    }

    #[test]
    fn the_flags_decide_when_a_life_driven_light_starts_and_repeats() {
        const PERIOD: u16 = 419;
        let life = |flags: u32, theta: f32| {
            let mut body = one_shot_light(theta);
            set_flags(&mut body, flags);
            body[EMISSION_PERIOD_OFFSET..EMISSION_PERIOD_OFFSET + 2]
                .copy_from_slice(&PERIOD.to_le_bytes());
            let light = Generator::parse_point_light(&body).unwrap().unwrap();
            let life = light.life.unwrap();
            (light.auto_run, life.repeat, light.color[1])
        };
        let both = GEN_FLAG_AUTO_RUN | GEN_FLAG_CONTINUOUS;
        assert_eq!(life(both, 12.0), (true, Some(2000.0), 1.0));
        assert_eq!(life(both, 0.0), (true, Some(2000.0), 1.0));
        assert_eq!(life(GEN_FLAG_AUTO_RUN, 0.0), (true, Some(420.0), 1.0));
        assert_eq!(life(GEN_FLAG_CONTINUOUS, 12.0), (false, Some(2000.0), 0.0));
    }

    #[test]
    fn a_position_life_track_needs_the_updater_of_its_axis() {
        let height = SEC3_OPCODE_POSITION_X_APPLIER + 1;
        let body = life_light(10.0, &[height, SEC3_OPCODE_POSITION_Z_APPLIER]);
        let life = Generator::parse_point_light(&body)
            .unwrap()
            .unwrap()
            .life
            .unwrap();
        assert_eq!(
            life.position.map(|track| track.map(|track| track.id)),
            [None, Some(*b"pppp"), None]
        );
    }

    #[test]
    fn a_red_life_track_needs_its_updater() {
        for (updater, want) in [(POINT_LIGHT_RED_LIFE_UPDATE, true), (0x0E, false)] {
            let body = life_light(10.0, &[updater]);
            let light = Generator::parse_point_light(&body).unwrap().unwrap();
            let color = light.life.unwrap().color;
            let red = color[0].map(|track| track.id);
            assert_eq!(red, want.then_some(*b"lp1r"));
            assert_eq!(color[1..], [None; 2]);
        }
    }

    #[test]
    fn a_multiplier_life_track_alone_gives_a_light_its_life() {
        let mut body = make_body();
        let mut setup = vec![0u8; 32];
        setup[29] = Generator::LINKED_DATA_POINT_LIGHT;
        setup[30..32].copy_from_slice(&70u16.to_le_bytes());
        push_block(&mut body, 0x01, 9, &setup);
        let params: Vec<_> = [10.0f32, 6.0, 0.0, 0.0]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        push_block(&mut body, 0x58, 5, &params);
        body.extend(clock_block(
            POINT_LIGHT_MULTIPLIER_LIFE_TRACK_SETUP,
            b"k000",
        ));
        body.extend([0; 4]);
        let without = Generator::parse_point_light(&body).unwrap().unwrap();
        assert_eq!(without.life, None);

        let tick_offset = body.len() as u32 + 16;
        body[0x78..0x7C].copy_from_slice(&tick_offset.to_le_bytes());
        push_block(&mut body, POINT_LIGHT_MULTIPLIER_LIFE_UPDATE, 1, &[]);
        body.extend([0; 4]);
        let light = Generator::parse_point_light(&body).unwrap().unwrap();
        let life = light.life.unwrap();
        assert_eq!(life.theta, None);
        assert_eq!(life.theta_multiplier.map(|track| track.id), Some(*b"k000"));
        assert_eq!((life.frames, life.repeat), (70.0, None));
    }

    #[test]
    fn a_light_reads_its_expiry_child_and_what_it_takes_from_a_parent() {
        let mut body = one_shot_light(0.0);
        assert_eq!(expiry_child(&body), None);
        let expiry_offset = body.len() as u32 + 16;
        body[EXPIRY_OPS_OFFSET..EXPIRY_OPS_OFFSET + 4]
            .copy_from_slice(&expiry_offset.to_le_bytes());
        push_block(&mut body, EXPIRY_CHILD, 3, b"\0\0\0\0p_e4");
        body.extend([0; 4]);
        let light = Generator::parse_point_light(&body).unwrap().unwrap();
        assert_eq!(light.expiry_child, Some(*b"p_e4"));
        assert_eq!(light.parent, PointLightParent::default());

        let mut child = make_body();
        let mut setup = vec![0u8; 32];
        setup[29] = Generator::LINKED_DATA_POINT_LIGHT;
        push_block(&mut child, 0x01, 9, &setup);
        push_block(&mut child, POINT_LIGHT_PARENT_POSITION, 1, &[]);
        push_block(&mut child, 0x58, 5, &[0; 16]);
        push_block(&mut child, POINT_LIGHT_PARENT_THETA, 1, &[]);
        child.extend([0; 4]);
        let parent = Generator::parse_point_light(&child)
            .unwrap()
            .unwrap()
            .parent;
        assert_eq!(
            parent,
            PointLightParent {
                position: true,
                theta: true,
                ..PointLightParent::default()
            }
        );
    }

    #[test]
    fn a_range_life_track_needs_its_updater() {
        for (updater, want) in [(POINT_LIGHT_RANGE_LIFE_UPDATE, true), (0x0E, false)] {
            let mut body = life_light(10.0, &[updater]);
            set_flags(&mut body, GEN_FLAG_AUTO_RUN);
            let light = Generator::parse_point_light(&body).unwrap().unwrap();
            let range = light.life.unwrap().range.map(|track| track.id);
            assert_eq!(range, want.then_some(*b"ltrg"));
        }
    }

    #[test]
    fn non_point_light_generator_is_none() {
        let mut body = make_body();
        let mut setup = vec![0u8; 32];
        setup[29] = 0x3D;
        push_block(&mut body, 0x01, 9, &setup);
        push_block(&mut body, 0x16, 2, &[255, 255, 255, 255]);
        body.push(0x00);
        assert!(Generator::parse_point_light(&body).unwrap().is_none());
    }

    #[test]
    fn point_light_without_params_is_none() {
        let mut body = make_body();
        let mut setup = vec![0u8; 32];
        setup[29] = 0x47;
        push_block(&mut body, 0x01, 9, &setup);
        body.push(0x00);
        assert!(Generator::parse_point_light(&body).unwrap().is_none());
    }

    #[test]
    fn parses_cloud_generator_camfollow_and_attach() {
        // cld1: attach None, cfg camFollow, linked StaticMesh id "clod", base [0,20,0].
        let mut body = make_body();
        body[0] = 0x00; // attach nibble = None
        let mut cmd = vec![0u8; 36];
        cmd[0] = 0x01;
        cmd[1] = 0x09;
        cmd[4..6].copy_from_slice(&0x0004u16.to_le_bytes()); // config: camFollow
        cmd[4 + 8..4 + 12].copy_from_slice(b"clod");
        cmd[4 + 20..4 + 24].copy_from_slice(&20.0f32.to_le_bytes()); // base.y
        cmd[4 + 29] = 0x0B; // linked StaticMesh particle
        body.extend_from_slice(&cmd);

        // 0x0F initial-scale block (size_words=4 -> 12-byte payload).
        let mut scl = vec![0x0Fu8, 0x04, 0x00, 0x00];
        scl.extend_from_slice(&7.0f32.to_le_bytes());
        scl.extend_from_slice(&5.0f32.to_le_bytes());
        scl.extend_from_slice(&7.0f32.to_le_bytes());
        body.extend_from_slice(&scl);

        let g = Generator::parse_cloud_generator(*b"cld1", &body)
            .unwrap()
            .unwrap();
        assert_eq!(g.linked_id, *b"clod");
        assert!(g.follow_camera);
        assert!(g.is_camera_cloud());
        assert!(!g.is_sun_attached());
        assert!((g.base_position[1] - 20.0).abs() < 1e-6);
        assert_eq!(g.color_r_track, None);
        assert_eq!(g.scale, [7.0, 5.0, 7.0]);
    }

    fn clock_block(opcode: u8, id: &[u8; 4]) -> Vec<u8> {
        // KeyFrameValueSetup: size_words=4 (16-byte block); expect32(0) at payload+0,
        // keyframe DAT-id at payload+4, config u32 at payload+8.
        let mut blk = vec![0u8; 16];
        blk[0] = opcode;
        blk[1] = 0x04;
        blk[8..12].copy_from_slice(id);
        blk
    }

    #[test]
    fn cloud_generator_collects_tod_color_tracks() {
        // cld1 with 0x60/0x61/0x62 RGB + 0x63 alpha-mult ToD-color setups after 0x01.
        let mut body = make_body();
        body[0] = 0x00;
        let mut cmd = vec![0u8; 36];
        cmd[0] = 0x01;
        cmd[1] = 0x09;
        cmd[4 + 8..4 + 12].copy_from_slice(b"clod");
        cmd[4 + 29] = 0x0B;
        body.extend_from_slice(&cmd);
        for (opcode, id) in [
            (0x60u8, b"kcr1"),
            (0x61, b"kcg1"),
            (0x62, b"kcb1"),
            (0x63, b"kca1"),
        ] {
            body.extend_from_slice(&clock_block(opcode, id));
        }

        let g = Generator::parse_cloud_generator(*b"cld1", &body)
            .unwrap()
            .unwrap();
        assert_eq!(g.color_r_track, Some(*b"kcr1"));
        assert_eq!(g.color_g_track, Some(*b"kcg1"));
        assert_eq!(g.color_b_track, Some(*b"kcb1"));
        assert_eq!(g.alpha_mult_track, Some(*b"kca1"));
    }

    #[test]
    fn sun_generator_collects_specular_color_tracks() {
        // sun1 with 0x6D/0x6E/0x6F ToD-specular RGB setups (ksr1/ksg1/ksb1).
        let mut body = make_body();
        body[0] = 0x0E;
        let mut cmd = vec![0u8; 36];
        cmd[0] = 0x01;
        cmd[1] = 0x09;
        cmd[4 + 8..4 + 12].copy_from_slice(b"suns");
        cmd[4 + 29] = 0x0B;
        body.extend_from_slice(&cmd);
        for (opcode, id) in [(0x6Du8, b"ksr1"), (0x6E, b"ksg1"), (0x6F, b"ksb1")] {
            body.extend_from_slice(&clock_block(opcode, id));
        }

        let g = Generator::parse_cloud_generator(*b"sun1", &body)
            .unwrap()
            .unwrap();
        assert_eq!(g.color_r_track, Some(*b"ksr1"));
        assert_eq!(g.color_g_track, Some(*b"ksg1"));
        assert_eq!(g.color_b_track, Some(*b"ksb1"));
        assert_eq!(g.alpha_mult_track, None);
    }

    fn cloud_setup_with_elem_flags(elem_flags: u32) -> Vec<u8> {
        let mut body = make_body();
        body[0] = 0x00;
        let mut cmd = vec![0u8; 36];
        cmd[0] = 0x01;
        cmd[1] = 0x09;
        cmd[4..8].copy_from_slice(&elem_flags.to_le_bytes());
        cmd[4 + 8..4 + 12].copy_from_slice(b"clod");
        cmd[4 + 29] = 0x0B;
        body.extend_from_slice(&cmd);
        body
    }

    // The follow-camera bit and the no-fog bit are two halves of ONE u32 (research/XIClient
    // CYyGenerator.cpp HandleOne), so reading only the low u16 silently drops fog control. Words
    // measured off ROM/0/115.DAT weat/clod: cld1 0x02440004, cld2 0x00440004.
    #[test]
    fn cloud_generator_reads_fog_and_camera_bits_from_one_word() {
        let unfogged =
            Generator::parse_cloud_generator(*b"cld1", &cloud_setup_with_elem_flags(0x0244_0004))
                .unwrap()
                .unwrap();
        assert!(unfogged.follow_camera);
        assert!(!unfogged.fog_enabled);

        let fogged =
            Generator::parse_cloud_generator(*b"cld2", &cloud_setup_with_elem_flags(0x0044_0004))
                .unwrap()
                .unwrap();
        assert!(fogged.follow_camera);
        assert!(fogged.fog_enabled);
    }

    #[test]
    fn cloud_generator_of_the_specular_class_is_unfogged() {
        let parsed = |elem_flags: u32| {
            Generator::parse_cloud_generator(*b"cld1", &cloud_setup_with_elem_flags(elem_flags))
                .unwrap()
                .unwrap()
                .fog_enabled
        };
        assert!(!parsed(0x0144_0004));
        assert!(parsed(0x0164_0004));
        assert!(parsed(0x0154_0004));
    }

    #[test]
    fn parses_sun_attached_generator() {
        // sun1: attach 0xE (Sun), no camFollow, linked "suns".
        let mut body = make_body();
        body[0] = 0x0E;
        let mut cmd = vec![0u8; 36];
        cmd[0] = 0x01;
        cmd[1] = 0x09;
        cmd[4..6].copy_from_slice(&0x00c0u16.to_le_bytes());
        cmd[4 + 8..4 + 12].copy_from_slice(b"suns");
        cmd[4 + 29] = 0x0B;
        body.extend_from_slice(&cmd);

        let g = Generator::parse_cloud_generator(*b"sun1", &body)
            .unwrap()
            .unwrap();
        assert_eq!(g.linked_id, *b"suns");
        assert!(!g.follow_camera);
        assert!(g.is_sun_attached());
        assert!(!g.is_camera_cloud());
    }
}
