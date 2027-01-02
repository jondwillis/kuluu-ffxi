//! The bodies and heads that act in the creation movies: skeleton, skinned
//! meshes, materials and textures
//! (docs/character-creation-movie-format-implement-084c-w722-20261226.json).

use glam::{Mat4, Quat, Vec2, Vec3};

use crate::creation_movie::{
    read_f32, read_u32, CreationMovieError, MotionChannels, Result, MAGIC, UNIT,
};

const MODEL_MAGIC: &[u8] = b"DMB\0";
/// Marks a pointer that the file leaves empty.
const FILLER: u32 = 0xefbe_ddba;
const NONE: u32 = u32::MAX;

const COUNTS: usize = 0x10;
const LISTS: usize = 0xc0;
const BLOCK_HEADER: usize = 0x40;
const KIND: usize = 0x10;
const BODY: usize = 0x60;

const SKELETON_REF: u32 = 0xedfe_edfe;
const SKIN_REF: u32 = 0xbc;

const NAME_OF_MATERIAL: u32 = 1;
const NAME_OF_MESH: u32 = 3;

/// Meshes with this flag blend by the alpha of their texture. The others keep
/// other data in it.
const BLENDED: u32 = 0x4000;

const POSITIONS: u32 = 0;
const NORMALS: u32 = 1;
const COORDINATES: u32 = 2;

/// A joint, its place under its parent and the motion channels that move it.
#[derive(Debug, Clone, PartialEq)]
struct Joint {
    parent: Option<usize>,
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
    /// First channels of the parts a motion replaces.
    position_channel: Option<usize>,
    rotation_channel: Option<usize>,
    scale_channel: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelMesh {
    pub name: String,
    /// Texture coordinates, down and to the right from the first pixel.
    pub coordinates: Vec<[f32; 2]>,
    pub triangles: Vec<[u32; 3]>,
    pub blended: bool,
    material: usize,
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    pulls: Vec<Pull>,
}

/// One joint's share of one vertex. The shares of a vertex add up to one.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pull {
    vertex: u32,
    joint: u32,
    weight: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelMaterial {
    pub name: String,
    pub tint: [f32; 3],
    /// How much of the tint the lights reach.
    pub diffuse: f32,
    /// How much of the tint shows with no light.
    pub emissive: f32,
    /// The skin kind, which the reference draws with no light at full
    /// strength.
    pub unlit: bool,
    texture: Option<usize>,
    strands: Option<Strands>,
    leaves_glow: Option<HairGlow>,
    reflection: Option<Reflection>,
}

/// The axes on which a material mirrors the sight line to pick a texel of its
/// reflection map
/// (docs/creation-sheen-implement-ae58-w54-20270102.json).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SheenAxes {
    /// The third axis points toward the key light, and nothing shows where the
    /// mirrored line runs away from it. `spread` scales the coordinate about
    /// the centre of the map.
    KeyLight {
        spread: f32,
    },
    World,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Reflection {
    map: usize,
    axes: SheenAxes,
    masked: bool,
}

/// The reflection that skin, clothes and eyes add over their own colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sheen<'a> {
    pub map: &'a ModelTexture,
    pub axes: SheenAxes,
    /// Whether the alpha of the base texture scales the reflection.
    pub masked: bool,
}

/// The way hair runs over its texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrandAxis {
    U,
    V,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Strands {
    axis: StrandAxis,
    highlight: Option<usize>,
}

/// What hair shows with no light. The reference keeps the choice of the last
/// opaque mesh it drew before the hair, so it follows the order of the meshes
/// (docs/creation-hair-highlight-implement-ae58-w37-20270102.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HairGlow {
    /// The emissive share of the hair's own material.
    Emissive,
    /// The share the lights reach, once more.
    Diffuse,
}

/// The highlight that hair takes along its strands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HairShine<'a> {
    pub highlight: &'a ModelTexture,
    pub axis: StrandAxis,
    pub glow: HairGlow,
}

/// An image of RGBA bytes, the top row first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelTexture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// The vertices of one mesh in a pose, in zone units with +Y up.
#[derive(Debug, Clone, PartialEq)]
pub struct PosedMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
}

/// The matrix of every joint, in movie units.
#[derive(Debug, Clone, PartialEq)]
pub struct Pose(Vec<Mat4>);

impl Pose {
    pub(crate) fn joint(&self, index: usize) -> Option<Mat4> {
        self.0.get(index).copied()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreationModel {
    joints: Vec<Joint>,
    /// Takes a vertex from the resting model to the space of each joint.
    unrest: Vec<Mat4>,
    channel_count: usize,
    pub meshes: Vec<ModelMesh>,
    materials: Vec<ModelMaterial>,
    textures: Vec<Option<ModelTexture>>,
}

impl CreationModel {
    /// Decodes a model from its two files: the materials and textures, and the
    /// geometry they cover.
    pub fn parse(model: &[u8], geometry: &[u8]) -> Result<Self> {
        let model = ModelFile::parse(model)?;
        let mut file = Reader::new(geometry);
        let mut meshes = Vec::with_capacity(model.objects.len());
        for object in &model.objects {
            let body = file.block("SHAPE: TriStrip")?;
            meshes.push(parse_mesh(body, object)?);
        }
        let mut joints = Vec::new();
        for &reference in &model.updaters {
            if reference == SKELETON_REF {
                joints = parse_skeleton(file.block("SKELETON: Skeleton")?)?;
            } else if reference >> 24 == SKIN_REF {
                let mesh = meshes
                    .get_mut((reference & 0xffff) as usize)
                    .ok_or(CreationMovieError::Model("skin of no mesh"))?;
                mesh.pulls = parse_skin(file.block("SKIN: Skin")?, mesh.positions.len())?;
            }
        }
        let pulled = |mesh: &ModelMesh| {
            mesh.pulls
                .iter()
                .all(|pull| (pull.joint as usize) < joints.len())
        };
        if joints.is_empty() || !meshes.iter().all(pulled) {
            return Err(CreationMovieError::Model("skin of no joint"));
        }
        let channel_count = bind_channels(&mut joints);
        let mut decoded = Self {
            joints,
            unrest: Vec::new(),
            channel_count,
            meshes,
            materials: model.materials,
            textures: model.textures,
        };
        decoded.unrest = decoded
            .pose(None, 0.0, None)?
            .0
            .iter()
            .map(Mat4::inverse)
            .collect();
        Ok(decoded)
    }

    /// The joints `seconds` into a motion, or at rest without one. `mount`
    /// replaces the position and turn of the root, which keeps its own scale.
    pub(crate) fn pose(
        &self,
        motion: Option<&MotionChannels>,
        seconds: f32,
        mount: Option<Mat4>,
    ) -> Result<Pose> {
        if let Some(motion) = motion {
            if motion.channel_count() != self.channel_count {
                return Err(CreationMovieError::Channels(
                    motion.channel_count(),
                    self.channel_count,
                ));
            }
        }
        let moved = |channel: Option<usize>, rest: Vec3| match (motion, channel) {
            (Some(motion), Some(first)) => Vec3::from_array(motion.sample_from(first, seconds)),
            _ => rest,
        };
        let mut pose: Vec<Mat4> = Vec::with_capacity(self.joints.len());
        for joint in &self.joints {
            let mut position = moved(joint.position_channel, joint.position);
            let mut rotation = match (motion, joint.rotation_channel) {
                (Some(motion), Some(first)) => Quat::from_array(motion.sample_from(first, seconds)),
                _ => joint.rotation,
            }
            .normalize();
            let scale = moved(joint.scale_channel, joint.scale);
            if let (None, Some(mount)) = (joint.parent, mount) {
                (_, rotation, position) = mount.to_scale_rotation_translation();
            }
            let local = Mat4::from_scale_rotation_translation(scale, rotation, position);
            pose.push(joint.parent.map_or(local, |parent| pose[parent] * local));
        }
        Ok(Pose(pose))
    }

    pub(crate) fn skin(&self, mesh: &ModelMesh, pose: &Pose) -> PosedMesh {
        let turns: Vec<Mat4> = pose
            .0
            .iter()
            .zip(&self.unrest)
            .map(|(joint, unrest)| *joint * *unrest)
            .collect();
        let mut positions = vec![Vec3::ZERO; mesh.positions.len()];
        let mut normals = vec![Vec3::ZERO; mesh.normals.len()];
        for pull in &mesh.pulls {
            let turn = &turns[pull.joint as usize];
            let vertex = pull.vertex as usize;
            positions[vertex] += turn.transform_point3(mesh.positions[vertex]) * pull.weight;
            normals[vertex] += turn.transform_vector3(mesh.normals[vertex]) * pull.weight;
        }
        PosedMesh {
            positions: positions.iter().map(|p| (*p * UNIT).to_array()).collect(),
            normals: normals
                .iter()
                .map(|n| n.normalize_or(Vec3::Y).to_array())
                .collect(),
        }
    }

    /// The material of a mesh. A name that ends in `CHG`, a digit and `MT` has
    /// a sibling per digit, and `variant` picks one where it exists.
    pub fn material(&self, mesh: &ModelMesh, variant: u8) -> &ModelMaterial {
        let own = &self.materials[mesh.material];
        own.name
            .strip_suffix("MT")
            .filter(|stem| stem.ends_with(|last: char| last.is_ascii_digit()))
            .map(|stem| &stem[..stem.len() - 1])
            .filter(|stem| stem.ends_with("CHG"))
            .and_then(|stem| {
                let wanted = format!("{stem}{variant}MT");
                self.materials.iter().find(|other| other.name == wanted)
            })
            .unwrap_or(own)
    }

    pub fn texture(&self, material: &ModelMaterial) -> Option<&ModelTexture> {
        self.textures.get(material.texture?)?.as_ref()
    }

    pub fn sheen(&self, material: &ModelMaterial) -> Option<Sheen<'_>> {
        let reflection = material.reflection?;
        Some(Sheen {
            map: self.textures.get(reflection.map)?.as_ref()?,
            axes: reflection.axes,
            masked: reflection.masked,
        })
    }

    /// The highlight of a hair material; the other kinds have none.
    pub fn hair_shine(&self, material: &ModelMaterial, variant: u8) -> Option<HairShine<'_>> {
        let strands = material.strands?;
        let glow = self
            .meshes
            .iter()
            .filter(|mesh| !mesh.blended)
            .filter_map(|mesh| self.material(mesh, variant).leaves_glow)
            .next_back()
            .unwrap_or(HairGlow::Emissive);
        Some(HairShine {
            highlight: self.textures.get(strands.highlight?)?.as_ref()?,
            axis: strands.axis,
            glow,
        })
    }
}

impl ModelMesh {
    /// The direction in which the texture runs along `axis` at each vertex of
    /// a pose, at right angles to the normal. Zero where it has none.
    pub fn strands(&self, posed: &PosedMesh, axis: StrandAxis) -> Vec<[f32; 3]> {
        let mut sums = vec![Vec3::ZERO; posed.positions.len()];
        for corners in &self.triangles {
            let [a, b, c] = corners.map(|corner| corner as usize);
            let place = |corner: usize| Vec3::from(posed.positions[corner]);
            let texel = |corner: usize| Vec2::from(self.coordinates[corner]);
            let (right, down) = (place(b) - place(a), place(c) - place(a));
            let (across, along) = (texel(b) - texel(a), texel(c) - texel(a));
            let run = match axis {
                StrandAxis::U => right * along.y - down * across.y,
                StrandAxis::V => down * across.x - right * along.x,
            } / across.perp_dot(along);
            if run.is_finite() {
                for corner in [a, b, c] {
                    sums[corner] += run;
                }
            }
        }
        sums.iter()
            .zip(&posed.normals)
            .map(|(sum, normal)| {
                let normal = Vec3::from(*normal);
                let along = sum.normalize_or_zero();
                (along - normal * along.dot(normal))
                    .normalize_or_zero()
                    .to_array()
            })
            .collect()
    }
}

/// Hands out channels joint by joint: position, rotation, then scale, for the
/// parts that move.
fn bind_channels(joints: &mut [Joint]) -> usize {
    let mut next = 0;
    let mut bind = |channel: &mut Option<usize>, width: usize| {
        if let Some(first) = channel {
            *first = next;
            next += width;
        }
    };
    for joint in joints {
        bind(&mut joint.position_channel, 3);
        bind(&mut joint.rotation_channel, 4);
        bind(&mut joint.scale_channel, 3);
    }
    next
}

/// Reads a file from front to back.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    fn at(bytes: &'a [u8], at: usize) -> Self {
        Self { bytes, at }
    }

    fn take(&mut self, size: usize, part: &'static str) -> Result<&'a [u8]> {
        let taken = self
            .at
            .checked_add(size)
            .and_then(|end| self.bytes.get(self.at..end))
            .ok_or(CreationMovieError::Truncated(part))?;
        self.at += size;
        Ok(taken)
    }

    fn u32(&mut self, part: &'static str) -> Result<u32> {
        let value = read_u32(self.bytes, self.at, part)?;
        self.at += 4;
        Ok(value)
    }

    fn f32(&mut self, part: &'static str) -> Result<f32> {
        let value = read_f32(self.bytes, self.at, part)?;
        self.at += 4;
        Ok(value)
    }

    fn vec3(&mut self, part: &'static str) -> Result<Vec3> {
        Ok(Vec3::new(self.f32(part)?, self.f32(part)?, self.f32(part)?))
    }

    /// `count` values of `size` bytes. The size check comes before any
    /// allocation, because the count is file data.
    fn values(&mut self, count: usize, size: usize, part: &'static str) -> Result<Self> {
        let size = count
            .checked_mul(size)
            .ok_or(CreationMovieError::Truncated(part))?;
        Ok(Self::new(self.take(size, part)?))
    }

    fn words(&mut self, count: usize, part: &'static str) -> Result<Vec<u32>> {
        let mut values = self.values(count, 4, part)?;
        (0..count).map(|_| values.u32(part)).collect()
    }

    fn align(&mut self) {
        self.at = self.at.next_multiple_of(16);
    }

    /// Text up to its zero, padded to a whole word.
    fn text(&mut self) -> Result<String> {
        let rest = self.bytes.get(self.at..).unwrap_or_default();
        let length = rest
            .iter()
            .position(|&byte| byte == 0)
            .ok_or(CreationMovieError::Truncated("names"))?;
        self.at = (self.at + length + 1).next_multiple_of(4);
        Ok(String::from_utf8_lossy(&rest[..length]).into_owned())
    }

    /// The body of the next geometry block, which must be of `kind`.
    fn block(&mut self, kind: &'static str) -> Result<&'a [u8]> {
        self.align();
        let size = read_u32(self.bytes, self.at + 4, "block header")? as usize;
        self.take(BLOCK_HEADER, "block header")?;
        let body = self.take(size, "block")?;
        let named = body
            .get(KIND..)
            .is_some_and(|text| text.starts_with(kind.as_bytes()));
        if !body.starts_with(MAGIC) || !named {
            return Err(CreationMovieError::Model(kind));
        }
        Ok(body)
    }
}

/// What a mesh takes from the model file.
struct ModelObject {
    name: String,
    material: usize,
    flags: u32,
}

struct ModelFile {
    objects: Vec<ModelObject>,
    materials: Vec<ModelMaterial>,
    textures: Vec<Option<ModelTexture>>,
    updaters: Vec<u32>,
}

/// A list's length, and the entries the file keeps room for.
#[derive(Clone, Copy)]
struct Count {
    used: usize,
    room: usize,
}

impl ModelFile {
    fn parse(bytes: &[u8]) -> Result<Self> {
        if !bytes.starts_with(MODEL_MAGIC) {
            return Err(CreationMovieError::Model("header"));
        }
        let word = |at: usize| read_u32(bytes, COUNTS + at, "counts").map(|n| n as usize);
        let count = |at: usize| -> Result<Count> {
            let used = word(at)?;
            Ok(Count {
                used,
                room: used.max(word(at + 4)?),
            })
        };
        let textures = count(0x24)?;
        let materials = count(0x34)?;
        let updaters = count(0x44)?;
        let objects = count(0x58)?;
        let extras = count(0x68)?;
        let names = count(0x7c)?;
        let files = count(0x90)?;
        let tail = word(0x5c)?.max(word(0xa4)?);

        let mut file = Reader::at(bytes, LISTS);
        let mut list = |count: Count| file.words(count.room, "lists");
        for skipped in [textures, textures, materials, materials, updaters] {
            list(skipped)?;
        }
        let mut updater_refs = list(updaters)?;
        updater_refs.truncate(updaters.used);
        list(objects)?;
        let matrices = list(objects)?;
        let flags = list(objects)?;
        for skipped in [extras, extras, names] {
            list(skipped)?;
        }
        let name_kinds = list(names)?;
        let name_indices = list(names)?;
        for skipped in [files, files, files] {
            list(skipped)?;
        }
        let object_materials = list(objects)?;
        list(objects)?;
        file.words(tail, "lists")?;

        file.align();
        let textures = (0..textures.used)
            .map(|_| parse_texture(&mut file))
            .collect::<Result<Vec<_>>>()?;
        file.align();
        let mut materials = (0..materials.used)
            .map(|_| parse_material(&mut file))
            .collect::<Result<Vec<_>>>()?;
        file.align();
        // Every stored matrix is the identity.
        for _ in matrices[..objects.used].iter().filter(|m| **m == FILLER) {
            file.take(64, "matrices")?;
        }
        file.align();
        let mut objects: Vec<ModelObject> = object_materials[..objects.used]
            .iter()
            .zip(&flags)
            .map(|(&material, &flags)| ModelObject {
                name: String::new(),
                material: material as usize,
                flags,
            })
            .collect();
        if objects.iter().any(|o| o.material >= materials.len()) {
            return Err(CreationMovieError::Model("mesh without a material"));
        }
        for (&kind, &index) in name_kinds.iter().zip(&name_indices).take(names.used) {
            let name = file.text()?;
            let index = index as usize;
            let named = match kind {
                NAME_OF_MATERIAL => materials.get_mut(index).map(|m| &mut m.name),
                NAME_OF_MESH => objects.get_mut(index).map(|o| &mut o.name),
                _ => None,
            };
            if let Some(slot) = named {
                *slot = name;
            }
        }
        Ok(Self {
            objects,
            materials,
            textures,
            updaters: updater_refs,
        })
    }
}

/// The reflection map of a skin or cloth material.
fn parse_reflection(block: &[u8], skin: bool) -> Result<Option<Reflection>> {
    const PART: &str = "materials";
    const SKIN_MAP: usize = 0x54;
    const SKIN_SPREAD: usize = 0x15c;
    const SKIN_STRENGTH: usize = 0x160;
    const SKIN_FLAGS: usize = 0x164;
    const CLOTH_MAP: usize = 0x58;
    const CLOTH_MASK: usize = 0x5c;
    const CLOTH_SPREAD: usize = 0x80;
    const CLOTH_FLAGS: usize = 0xa0;
    const MASKED: u32 = 2;
    const EYE_MAP: usize = 0x50;
    const EYE_MASKED: u32 = 4;
    const WIDEST: f32 = 1.3;
    /// A skin map of this strength or less is not drawn.
    const FAINTEST: f32 = 0.001;

    let slot = |at: usize| -> Result<Option<usize>> {
        let index = read_u32(block, at, PART)?;
        Ok((index != FILLER).then_some(index as usize))
    };
    let flag = |at: usize, bit: u32| read_u32(block, at, PART).map(|flags| flags & bit != 0);
    let key_light = |at: usize| -> Result<SheenAxes> {
        Ok(SheenAxes::KeyLight {
            spread: WIDEST - read_f32(block, at, PART)?,
        })
    };
    if skin {
        let strength = read_f32(block, SKIN_STRENGTH, PART)?;
        return match slot(SKIN_MAP)? {
            Some(map) if strength > FAINTEST => Ok(Some(Reflection {
                map,
                axes: key_light(SKIN_SPREAD)?,
                masked: flag(SKIN_FLAGS, MASKED)?,
            })),
            _ => Ok(None),
        };
    }
    if let Some(map) = slot(CLOTH_MAP)? {
        // A mask map replaces the base's alpha. It is a grey image without an
        // alpha of its own, so it lets the whole reflection through.
        return Ok(Some(Reflection {
            map,
            axes: key_light(CLOTH_SPREAD)?,
            masked: flag(CLOTH_FLAGS, MASKED)? && slot(CLOTH_MASK)?.is_none(),
        }));
    }
    slot(EYE_MAP)?
        .map(|map| {
            Ok(Reflection {
                map,
                axes: SheenAxes::World,
                masked: flag(CLOTH_FLAGS, EYE_MASKED)?,
            })
        })
        .transpose()
}

fn parse_material(file: &mut Reader) -> Result<ModelMaterial> {
    const PART: &str = "materials";
    const TINT: usize = 0x28;
    const EMISSIVE: usize = 0x34;
    const DIFFUSE: usize = 0x38;
    const CLOTH_KIND: u32 = 0x000f_0001;
    const SKIN_KIND: u32 = 0x000f_0002;
    const HAIR_KIND: u32 = 0x000f_0005;
    const GLOSS: usize = 0x50;
    const ENVIRONMENT: usize = 0x58;
    const STRAND_AXIS: usize = 0x58;
    const HIGHLIGHT: usize = 0x64;
    // Each kind of material keeps its base texture in its own place.
    let kind = read_u32(file.bytes, file.at, PART)?;
    let (size, texture) = match kind {
        CLOTH_KIND => (0x180, 0x4c),
        SKIN_KIND => (0x16c, 0x50),
        HAIR_KIND => (0x6c, 0x60),
        _ => return Err(CreationMovieError::Model("material kind")),
    };
    let block = file.take(size, PART)?;
    let slot = |at: usize| -> Result<Option<usize>> {
        let index = read_u32(block, at, PART)?;
        Ok((index != FILLER).then_some(index as usize))
    };
    let leaves_glow = match kind {
        SKIN_KIND => Some(HairGlow::Diffuse),
        CLOTH_KIND if slot(ENVIRONMENT)?.is_some() => Some(HairGlow::Diffuse),
        CLOTH_KIND if slot(GLOSS)?.is_some() => Some(HairGlow::Emissive),
        _ => None,
    };
    let strands = (kind == HAIR_KIND)
        .then(|| -> Result<Strands> {
            Ok(Strands {
                axis: if read_u32(block, STRAND_AXIS, PART)? == 1 {
                    StrandAxis::U
                } else {
                    StrandAxis::V
                },
                highlight: slot(HIGHLIGHT)?,
            })
        })
        .transpose()?;
    let reflection = match kind {
        SKIN_KIND | CLOTH_KIND => parse_reflection(block, kind == SKIN_KIND)?,
        _ => None,
    };
    Ok(ModelMaterial {
        name: String::new(),
        tint: Reader::at(block, TINT).vec3(PART)?.to_array(),
        diffuse: f32::from_bits(read_u32(block, DIFFUSE, PART)?),
        emissive: f32::from_bits(read_u32(block, EMISSIVE, PART)?),
        unlit: kind == SKIN_KIND,
        texture: slot(texture)?,
        strands,
        leaves_glow,
        reflection,
    })
}

/// The longest texture side that every supported GPU accepts.
const MAX_TEXTURE_SIDE: u32 = 8192;

fn parse_texture(file: &mut Reader) -> Result<Option<ModelTexture>> {
    const PART: &str = "textures";
    file.align();
    let head = file.words(9, PART)?;
    if head[7] == NONE {
        return Ok(None);
    }
    let image = file.words(15, PART)?;
    let [width, height, depth] = [image[7], image[8], image[9]];
    let [entry_size, entries] = [image[12] as usize, image[13] as usize];
    let pixels = if image[10] == FILLER {
        let sides = 1..=MAX_TEXTURE_SIDE;
        if !sides.contains(&width) || !sides.contains(&height) {
            return Err(CreationMovieError::Model("image size"));
        }
        file.align();
        let count = (width as usize)
            .checked_mul(height as usize)
            .ok_or(CreationMovieError::Truncated(PART))?;
        Some(file.values(count, depth as usize, PART)?.bytes)
    } else {
        None
    };
    let palette = if image[14] == NONE {
        None
    } else {
        file.align();
        Some(file.values(entries, entry_size, PART)?.bytes)
    };
    let Some(pixels) = pixels else {
        return Ok(None);
    };
    let pixels = match (depth, palette) {
        (1, Some(palette)) if entry_size == 4 => pixels
            .iter()
            .map(|&index| {
                let at = usize::from(index) * 4;
                palette.get(at..at + 4)
            })
            .collect::<Option<Vec<_>>>()
            .ok_or(CreationMovieError::Model("palette index"))?
            .concat(),
        (1, None) => pixels.iter().flat_map(|&v| [v, v, v, u8::MAX]).collect(),
        (3, None) => pixels
            .chunks(3)
            .flat_map(|p| [p[0], p[1], p[2], u8::MAX])
            .collect(),
        (4, None) => pixels.to_vec(),
        _ => return Err(CreationMovieError::Model("pixel format")),
    };
    Ok(Some(ModelTexture {
        width,
        height,
        pixels,
    }))
}

fn parse_mesh(body: &[u8], object: &ModelObject) -> Result<ModelMesh> {
    const PART: &str = "mesh";
    let mut file = Reader::at(body, BODY);
    let count = file.u32(PART)? as usize;
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut coordinates = Vec::new();
    for _ in 0..file.u32(PART)? {
        let kind = file.u32(PART)?;
        let width = file.u32(PART)? as usize;
        let size = width
            .checked_mul(4)
            .ok_or(CreationMovieError::Truncated(PART))?;
        let mut values = file.values(count, size, PART)?;
        match (kind, width) {
            (POSITIONS, 3) => {
                positions = (0..count)
                    .map(|_| values.vec3(PART))
                    .collect::<Result<_>>()?;
            }
            (NORMALS, 3) => {
                normals = (0..count)
                    .map(|_| values.vec3(PART))
                    .collect::<Result<_>>()?;
            }
            (COORDINATES, 2) => {
                coordinates = (0..count)
                    .map(|_| Ok([values.f32(PART)?, values.f32(PART)?]))
                    .collect::<Result<_>>()?;
            }
            _ => return Err(CreationMovieError::Model("vertex part")),
        }
    }
    if [positions.len(), normals.len(), coordinates.len()] != [count; 3] {
        return Err(CreationMovieError::Model("vertex parts"));
    }
    let codes = file.u32(PART)? as usize;
    let triangles = parse_strips(&file.words(codes, PART)?)?;
    if triangles.iter().flatten().any(|&v| v as usize >= count) {
        return Err(CreationMovieError::Model("triangle corner"));
    }
    Ok(ModelMesh {
        name: object.name.clone(),
        coordinates,
        triangles,
        blended: object.flags & BLENDED != 0,
        material: object.material,
        positions,
        normals,
        pulls: Vec::new(),
    })
}

/// Runs of corners behind a count of runs. A negative length starts a strip,
/// whose every second triangle turns the other way; a positive one starts a
/// list of loose triangles.
fn parse_strips(codes: &[u32]) -> Result<Vec<[u32; 3]>> {
    let short = || CreationMovieError::Truncated("strips");
    let (&runs, mut rest) = codes.split_first().ok_or_else(short)?;
    let mut triangles = Vec::new();
    for _ in 0..runs {
        let (&length, after) = rest.split_first().ok_or_else(short)?;
        let length = length.cast_signed();
        let (run, after) = after
            .split_at_checked(length.unsigned_abs() as usize)
            .ok_or_else(short)?;
        rest = after;
        if length < 0 {
            triangles.extend(run.windows(3).enumerate().map(|(i, corners)| {
                let [a, b, c] = [corners[0], corners[1], corners[2]];
                if i % 2 == 0 {
                    [a, b, c]
                } else {
                    [b, a, c]
                }
            }));
        } else {
            triangles.extend(run.chunks(3).filter_map(|c| <[u32; 3]>::try_from(c).ok()));
        }
    }
    Ok(triangles)
}

fn parse_skeleton(body: &[u8]) -> Result<Vec<Joint>> {
    const PART: &str = "skeleton";
    const JOINT_SIZE: usize = 64;
    let mut file = Reader::at(body, BODY);
    let count = file.u32(PART)? as usize;
    let mut file = file.values(count, JOINT_SIZE, PART)?;
    (0..count)
        .map(|index| {
            let position = file.vec3(PART)?;
            let rotation = Quat::from_array([
                file.f32(PART)?,
                file.f32(PART)?,
                file.f32(PART)?,
                file.f32(PART)?,
            ]);
            let scale = file.vec3(PART)?;
            // The values name how a part moves. Only zero, for a part that
            // rests, matters here; `bind_channels` sets the real channel.
            let mut moves = || file.u32(PART).map(|kind| (kind != 0).then_some(0));
            let [position_channel, rotation_channel, scale_channel] =
                [moves()?, moves()?, moves()?];
            file.take(8, PART)?;
            let parent = match file.u32(PART)? {
                NONE => None,
                parent if (parent as usize) < index => Some(parent as usize),
                _ => return Err(CreationMovieError::Model("joint order")),
            };
            Ok(Joint {
                parent,
                position,
                rotation,
                scale,
                position_channel,
                rotation_channel,
                scale_channel,
            })
        })
        .collect()
}

fn parse_skin(body: &[u8], vertices: usize) -> Result<Vec<Pull>> {
    const PART: &str = "skin";
    let mut file = Reader::at(body, BODY);
    let clusters = file.u32(PART)?;
    // The size of the largest cluster, which only sizes a buffer.
    file.u32(PART)?;
    let mut pulls = Vec::new();
    for _ in 0..clusters {
        let joint = file.u32(PART)?;
        let count = file.u32(PART)? as usize;
        let indices = file.words(count, PART)?;
        let mut weights = file.values(count, 4, PART)?;
        for vertex in indices {
            if vertex as usize >= vertices {
                return Err(CreationMovieError::Model("skin of no vertex"));
            }
            pulls.push(Pull {
                vertex,
                joint,
                weight: weights.f32(PART)?,
            });
        }
    }
    Ok(pulls)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(bytes: &mut Vec<u8>, values: &[u32]) {
        for value in values {
            bytes.extend(value.to_le_bytes());
        }
    }

    fn floats(bytes: &mut Vec<u8>, values: &[f32]) {
        for value in values {
            bytes.extend(value.to_le_bytes());
        }
    }

    fn align(bytes: &mut Vec<u8>) {
        bytes.resize(bytes.len().next_multiple_of(16), 0);
    }

    /// Two materials that differ by their digit, one mesh, and a skeleton, a
    /// skin and an updater without data. Room for two meshes is kept.
    fn model() -> Vec<u8> {
        let mut counts = [0_u32; 43];
        for (at, value) in [
            (0x24, 2), // textures
            (0x34, 2), // materials
            (0x44, 3), // updaters
            (0x58, 1), // meshes
            (0x5c, 2),
            (0x7c, 5), // names
            (0x90, 1), // file names
        ] {
            counts[at / 4] = value;
        }
        let mut bytes = MODEL_MAGIC.to_vec();
        bytes.resize(COUNTS, 0);
        words(&mut bytes, &counts);
        align(&mut bytes);
        assert_eq!(bytes.len(), LISTS);
        words(&mut bytes, &[0; 2 * 2 + 2 * 2 + 3]);
        words(&mut bytes, &[SKELETON_REF, SKIN_REF << 24, 0x401]);
        words(&mut bytes, &[0, 0, FILLER, 0, BLENDED | 0xc60, 0]);
        words(&mut bytes, &[0; 5]);
        words(&mut bytes, &[1, 1, 2, 3, 0]);
        words(&mut bytes, &[0, 1, 0, 0, 0]);
        words(&mut bytes, &[0; 3]);
        words(&mut bytes, &[0, 0, 0, 0]);
        words(&mut bytes, &[0; 2]);

        image(&mut bytes, [2, 1, 3], &[10, 20, 30, 40, 50, 60], &[]);
        let palette: Vec<u8> = (0..8).collect();
        image(&mut bytes, [1, 2, 1], &[1, 0], &palette);
        align(&mut bytes);
        for (texture, red) in [(0, 1.0), (1, 0.5)] {
            let mut material = vec![FILLER; 0x6c / 4];
            material[0] = 0x000f_0005;
            material[0x28 / 4] = f32::to_bits(red);
            material[0x2c / 4] = f32::to_bits(0.25);
            material[0x30 / 4] = f32::to_bits(0.125);
            material[0x34 / 4] = f32::to_bits(0.2);
            material[0x38 / 4] = f32::to_bits(0.75);
            material[0x58 / 4] = 2 - texture;
            material[0x60 / 4] = texture;
            material[0x64 / 4] = 1 - texture;
            words(&mut bytes, &material);
        }
        align(&mut bytes);
        floats(&mut bytes, &Mat4::IDENTITY.to_cols_array());
        for name in ["hairCHG1MT", "hairCHG2MT", "root", "hairShape", "hairTX"] {
            bytes.extend(name.as_bytes());
            bytes.push(0);
            bytes.resize(bytes.len().next_multiple_of(4), 0);
        }
        bytes
    }

    fn image(bytes: &mut Vec<u8>, [width, height, depth]: [u32; 3], pixels: &[u8], palette: &[u8]) {
        align(bytes);
        words(bytes, &[FILLER; 7]);
        words(bytes, &[FILLER, 1]);
        words(bytes, &[0; 7]);
        words(bytes, &[width, height, depth, FILLER, 0]);
        let entries = palette.len() as u32 / 4;
        let link = if palette.is_empty() { NONE } else { FILLER };
        words(bytes, &[4, entries, link]);
        align(bytes);
        bytes.extend(pixels);
        if !palette.is_empty() {
            align(bytes);
            bytes.extend(palette);
        }
    }

    fn block(bytes: &mut Vec<u8>, kind: &str, body: impl FnOnce(&mut Vec<u8>)) {
        let mut data = MAGIC.to_vec();
        data.resize(KIND, 0);
        data.extend(kind.as_bytes());
        data.resize(BODY, 0);
        body(&mut data);
        align(bytes);
        words(bytes, &[3, data.len() as u32]);
        bytes.resize(bytes.len() + BLOCK_HEADER - 8, 0);
        bytes.extend(data);
    }

    fn mesh_block(bytes: &mut Vec<u8>) {
        block(bytes, "SHAPE: TriStrip ver.2", |data| {
            words(data, &[4, 3, POSITIONS, 3]);
            for corner in [[0.0, 10.0], [0.0, 20.0], [5.0, 10.0], [5.0, 20.0]] {
                floats(data, &[corner[0], corner[1], 0.0]);
            }
            words(data, &[NORMALS, 3]);
            floats(data, &[0.0, 0.0, 1.0].repeat(4));
            words(data, &[COORDINATES, 2]);
            floats(data, &[0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0]);
            words(data, &[6, 1, (-4_i32).cast_unsigned(), 0, 2, 1, 3, 0]);
        });
    }

    /// A root at height 10 that moves and turns, and a joint 5 above it that
    /// turns and scales.
    fn geometry() -> Vec<u8> {
        let mut bytes = Vec::new();
        mesh_block(&mut bytes);
        block(&mut bytes, "SKELETON: Skeleton ver.4", |data| {
            words(data, &[2]);
            for (height, parts, parent) in [(10.0, [3, 4, 0], NONE), (5.0, [0, 4, 3], 0)] {
                floats(data, &[0.0, height, 0.0]);
                floats(data, &[0.0, 0.0, 0.0, 1.0]);
                floats(data, &[1.0; 3]);
                words(data, &parts);
                words(data, &[0, 0, parent]);
            }
        });
        block(&mut bytes, "SKIN: Skin ver.2", |data| {
            words(data, &[2, 3, 0, 3, 0, 2, 3]);
            floats(data, &[1.0, 1.0, 0.25]);
            words(data, &[1, 2, 1, 3]);
            floats(data, &[1.0, 0.75]);
        });
        bytes
    }

    fn decoded() -> CreationModel {
        CreationModel::parse(&model(), &geometry()).unwrap()
    }

    fn assert_near(found: [f32; 3], wanted: [f32; 3]) {
        let close = Vec3::from(found).abs_diff_eq(Vec3::from(wanted), 1.0e-5);
        assert!(close, "{found:?} is not {wanted:?}");
    }

    #[test]
    fn a_model_reads_its_mesh_and_the_look_of_each_variant() {
        let model = decoded();
        let mesh = &model.meshes[0];
        assert_eq!(mesh.name, "hairShape");
        assert!(mesh.blended);
        assert_eq!(mesh.triangles, [[0, 2, 1], [1, 2, 3]]);
        assert_eq!(mesh.coordinates[0], [0.0, 1.0]);

        let first = model.material(mesh, 1);
        assert_eq!(first.tint, [1.0, 0.25, 0.125]);
        assert_eq!(
            (first.emissive, first.diffuse, first.unlit),
            (0.2, 0.75, false)
        );
        let image = model.texture(first).unwrap();
        assert_eq!((image.width, image.height), (2, 1));
        assert_eq!(image.pixels, [10, 20, 30, 255, 40, 50, 60, 255]);

        let second = model.material(mesh, 2);
        assert_eq!(second.name, "hairCHG2MT");
        let image = model.texture(second).unwrap();
        assert_eq!(image.pixels, [4, 5, 6, 7, 0, 1, 2, 3]);
        assert_eq!(model.material(mesh, 3), first);
    }

    #[test]
    fn hair_names_its_highlight_and_the_way_its_strands_run() {
        let model = decoded();
        let shine = |variant| {
            let material = model.material(&model.meshes[0], variant);
            model.hair_shine(material, variant).unwrap()
        };
        assert_eq!(
            (shine(1).axis, shine(1).highlight.width),
            (StrandAxis::V, 1)
        );
        assert_eq!(
            (shine(2).axis, shine(2).highlight.width),
            (StrandAxis::U, 2)
        );
    }

    #[test]
    fn the_last_opaque_mesh_picks_what_hair_shows_without_light() {
        let glow = |left: &[Option<HairGlow>], blended_last| {
            let mut model = decoded();
            let (hair, look) = (model.meshes[0].clone(), model.materials[0].clone());
            model.meshes.clear();
            for (index, &leaves_glow) in left.iter().enumerate() {
                model.materials.push(ModelMaterial {
                    name: String::new(),
                    strands: None,
                    leaves_glow,
                    ..look.clone()
                });
                model.meshes.push(ModelMesh {
                    material: 2 + index,
                    blended: blended_last && index + 1 == left.len(),
                    ..hair.clone()
                });
            }
            model.hair_shine(&look, 1).unwrap().glow
        };
        use HairGlow::{Diffuse, Emissive};
        assert_eq!(
            glow(&[Some(Diffuse), Some(Emissive), None], false),
            Emissive
        );
        assert_eq!(glow(&[Some(Emissive), Some(Diffuse)], false), Diffuse);
        assert_eq!(glow(&[Some(Emissive), Some(Diffuse)], true), Emissive);
    }

    #[test]
    fn a_material_leaves_the_glow_of_its_last_pass() {
        let left = |kind: u32, slot: Option<usize>| {
            let mut words = vec![FILLER; 0x180 / 4];
            words[0] = kind;
            if let Some(at) = slot {
                words[at / 4] = 2;
            }
            let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            parse_material(&mut Reader::new(&bytes))
                .unwrap()
                .leaves_glow
        };
        assert_eq!(left(0x000f_0002, None), Some(HairGlow::Diffuse));
        assert_eq!(left(0x000f_0001, Some(0x58)), Some(HairGlow::Diffuse));
        assert_eq!(left(0x000f_0001, Some(0x50)), Some(HairGlow::Emissive));
        assert_eq!(left(0x000f_0001, None), None);
        assert_eq!(left(0x000f_0005, Some(0x58)), None);
    }

    /// A material whose slots are empty but for `words` and `values`.
    fn material(kind: u32, words: &[(usize, u32)], values: &[(usize, f32)]) -> ModelMaterial {
        let mut block = vec![FILLER; 0x180 / 4];
        block[0] = kind;
        for &(at, word) in words {
            block[at / 4] = word;
        }
        for &(at, value) in values {
            block[at / 4] = value.to_bits();
        }
        let bytes: Vec<u8> = block.iter().flat_map(|w| w.to_le_bytes()).collect();
        parse_material(&mut Reader::new(&bytes)).unwrap()
    }

    #[test]
    fn skin_and_cloth_mirror_toward_the_key_light() {
        let spread = |material: ModelMaterial| match material.reflection.unwrap().axes {
            SheenAxes::KeyLight { spread } => spread,
            SheenAxes::World => panic!("world axes"),
        };
        let skin = |strength| {
            material(
                0x000f_0002,
                &[(0x54, 1), (0x164, 2)],
                &[(0x15c, 0.5), (0x160, strength)],
            )
        };
        assert!((spread(skin(1.0)) - 0.8).abs() < 1.0e-6);
        assert!(skin(1.0).reflection.unwrap().masked);
        assert_eq!(skin(0.0).reflection, None);

        let cloth = |mask: u32| {
            material(
                0x000f_0001,
                &[(0x58, 1), (0x5c, mask), (0xa0, 2)],
                &[(0x80, 0.0)],
            )
        };
        assert!((spread(cloth(FILLER)) - 1.3).abs() < 1.0e-6);
        assert!(cloth(FILLER).reflection.unwrap().masked);
        assert!(!cloth(3).reflection.unwrap().masked);
    }

    #[test]
    fn eyes_mirror_on_the_axes_of_the_world() {
        let eye = material(0x000f_0001, &[(0x50, 1), (0xa0, 4)], &[]);
        let wanted = Reflection {
            map: 1,
            axes: SheenAxes::World,
            masked: true,
        };
        assert_eq!(eye.reflection, Some(wanted));
        assert_eq!(decoded().sheen(&eye).unwrap().map.width, 1);
        let plain = material(0x000f_0001, &[(0xa0, 0)], &[]);
        assert_eq!(decoded().sheen(&plain), None);
        let hair = material(0x000f_0005, &[(0x58, 1)], &[]);
        assert_eq!(hair.reflection, None);
    }

    #[test]
    fn strands_follow_the_texture_over_the_surface() {
        let model = decoded();
        let mesh = &model.meshes[0];
        let posed = model.skin(mesh, &model.pose(None, 0.0, None).unwrap());
        for strand in mesh.strands(&posed, StrandAxis::U) {
            assert_near(strand, [1.0, 0.0, 0.0]);
        }
        for strand in mesh.strands(&posed, StrandAxis::V) {
            assert_near(strand, [0.0, -1.0, 0.0]);
        }
        let flat = ModelMesh {
            coordinates: vec![[0.5; 2]; 4],
            ..mesh.clone()
        };
        for strand in flat.strands(&posed, StrandAxis::V) {
            assert_near(strand, [0.0; 3]);
        }
    }

    #[test]
    fn a_texture_without_a_drawable_size_is_an_error() {
        let mut size = Vec::new();
        words(&mut size, &[2, 1, 3, FILLER]);
        for width in [0, MAX_TEXTURE_SIDE + 1] {
            let mut bytes = model();
            let at = bytes
                .windows(size.len())
                .position(|found| found == size)
                .unwrap();
            bytes[at..at + 4].copy_from_slice(&width.to_le_bytes());
            assert!(matches!(
                CreationModel::parse(&bytes, &geometry()),
                Err(CreationMovieError::Model("image size"))
            ));
        }
    }

    #[test]
    fn a_model_at_rest_keeps_its_vertices() {
        let model = decoded();
        let rest = model.pose(None, 0.0, None).unwrap();
        let posed = model.skin(&model.meshes[0], &rest);
        assert_near(posed.positions[1], [0.0, 2.0, 0.0]);
        assert_near(posed.positions[3], [0.5, 2.0, 0.0]);
        assert_near(posed.normals[3], [0.0, 0.0, 1.0]);
    }

    #[test]
    fn channels_follow_the_joints_and_their_moving_parts() {
        let model = decoded();
        let half = std::f32::consts::FRAC_1_SQRT_2;
        // The root moves 10 along X. The upper joint turns a quarter about Z
        // and doubles.
        let motion = MotionChannels::still(&[
            10.0, 10.0, 0.0, 0.0, 0.0, 0.0, 1.0, //
            0.0, 0.0, half, half, 2.0, 2.0, 2.0,
        ]);
        let pose = model.pose(Some(&motion), 0.0, None).unwrap();
        let posed = model.skin(&model.meshes[0], &pose);
        assert_near(posed.positions[0], [1.0, 1.0, 0.0]);
        // Five above the upper joint becomes ten to its left.
        assert_near(posed.positions[1], [0.0, 1.5, 0.0]);
        // A quarter of (1.5, 2.0) and three quarters of (0.0, 2.5).
        assert_near(posed.positions[3], [0.375, 2.375, 0.0]);

        let short = MotionChannels::still(&[0.0; 13]);
        assert!(model.pose(Some(&short), 0.0, None).is_err());
    }

    #[test]
    fn a_mount_replaces_the_place_of_the_root() {
        let model = decoded();
        let quarter = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let mount = Mat4::from_rotation_translation(quarter, Vec3::new(0.0, 100.0, 0.0));
        let pose = model.pose(None, 0.0, Some(mount)).unwrap();
        let posed = model.skin(&model.meshes[0], &pose);
        assert_near(posed.positions[0], [0.0, 10.0, 0.0]);
        assert_near(posed.positions[1], [-1.0, 10.0, 0.0]);
        assert_near(posed.normals[0], [0.0, 0.0, 1.0]);
    }

    #[test]
    fn strips_alternate_and_loose_triangles_do_not() {
        let strip = (-5_i32).cast_unsigned();
        assert_eq!(
            parse_strips(&[2, strip, 0, 1, 2, 3, 4, 6, 5, 6, 7, 7, 6, 8]).unwrap(),
            [[0, 1, 2], [2, 1, 3], [2, 3, 4], [5, 6, 7], [7, 6, 8]]
        );
        assert!(parse_strips(&[1, strip, 0, 1]).is_err());
        assert!(parse_strips(&[]).is_err());
    }

    #[test]
    fn damaged_models_are_refused() {
        let (model, geometry) = (model(), geometry());
        for end in 0..model.len() {
            let parsed = CreationModel::parse(&model[..end], &geometry);
            // The last name is not used, and its padding is not read.
            assert!(parsed.is_err() || end + 4 > model.len(), "{end}");
        }
        for end in 0..geometry.len() {
            assert!(
                CreationModel::parse(&model, &geometry[..end]).is_err(),
                "{end}"
            );
        }
        let mut looped = Vec::new();
        mesh_block(&mut looped);
        block(&mut looped, "SKELETON: Skeleton ver.4", |data| {
            words(data, &[1]);
            floats(data, &[0.0; 10]);
            words(data, &[0; 6]);
        });
        assert!(CreationModel::parse(&model, &looped).is_err());
    }
}
