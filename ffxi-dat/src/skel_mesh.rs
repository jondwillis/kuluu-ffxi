use crate::datid::DatId;
use crate::vos2::{BONE_INDEX_MASK, MIRROR_AXIS_MASK};

const FLAG3_CLOTH_EFFECT: u8 = 0x01;
const FLAG3_USE_JOINT_ARRAY: u8 = 0x80;
const FLAG5_SYMMETRIC: u8 = 0x01;

const PART_CLASS_MASK: u8 = 0x0F;
const HAIR_CLASSES: std::ops::RangeInclusive<u8> = 1..=4;
/// The class of a record whose part mark is set, in a mesh that has a hair class.
/// See docs/charts/world-render-parts-hidden-by-equipment.md.
const MARKED_HAIR_CLASS: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshType {
    Strip,
    Mesh,
}

#[derive(Debug, Clone)]
pub struct RenderProperties {
    pub t_factor: [u8; 4],
    /// The block's spec_enabled word is non-zero.
    pub specular_highlight_enabled: bool,
    pub specular_highlight_power: f32,
    /// The part class. A mesh of the same actor can hide it; class 0 always draws.
    pub display_type_flag: u8,
    pub ambient_multiplier: f32,
    // Undecoded (research/xim SkeletonMeshSection.kt: flag0, flag2, flag3).
    pub flag0: u8,
    pub flag2: u8,
    pub flag3: u8,
}

impl Default for RenderProperties {
    fn default() -> Self {
        RenderProperties {
            t_factor: [0x80, 0x80, 0x80, 0x80],
            specular_highlight_enabled: false,
            specular_highlight_power: 0.0,
            display_type_flag: 0,
            ambient_multiplier: 1.0,
            flag0: 0,
            flag2: 0,
            flag3: 0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct JointRef {
    index: usize,
    flipped_index: usize,
    flip_axis: u8,
}

fn unpack_joint_ref(data: u16) -> JointRef {
    JointRef {
        index: (data & BONE_INDEX_MASK) as usize,
        flipped_index: ((data >> 7) & BONE_INDEX_MASK) as usize,
        flip_axis: ((data >> 14) & MIRROR_AXIS_MASK) as u8,
    }
}

#[derive(Debug, Clone)]
struct Vertex {
    p0: [f32; 3],
    p1: [f32; 3],
    n0: [f32; 3],
    n1: [f32; 3],
    joint0_weight: f32,
    joint1_weight: f32,
    joint_index0: u16,
    joint_index1: u16,
    joint_ref0: JointRef,
    joint_ref1: JointRef,
}

#[derive(Debug, Clone)]
pub struct SkinVertex {
    pub p0: [f32; 3],
    pub p1: [f32; 3],
    pub n0: [f32; 3],
    pub n1: [f32; 3],
    pub u: f32,
    pub v: f32,
    pub joint0_weight: f32,
    pub joint1_weight: f32,
    pub joint_index0: u16,
    pub joint_index1: u16,
    pub color: [u8; 4],
}

#[derive(Debug, Clone)]
pub struct MeshBuffer {
    pub mesh_type: MeshType,
    pub texture_name: String,
    pub render_properties: RenderProperties,
    /// True when the op supplies a colour per vertex (untextured `C`/`CS` ops). The client draws
    /// no such triangle (docs/charts/world-render-untextured-actor-triangles.md).
    /// Textured ops carry no colour. Their vertices hold [`MATERIAL_DIFFUSE_COLOR`] as a
    /// stand-in, and the renderer takes their ambient term from the material instead.
    pub has_vertex_color: bool,
    pub vertices: Vec<SkinVertex>,
    /// Present on the unmirrored buffers of a mesh with the cloth flag.
    pub cloth: Option<BufferCloth>,
}

/// One draw buffer's view of its mesh's cloth.
#[derive(Debug, Clone)]
pub struct BufferCloth {
    pub spec: std::sync::Arc<ClothSpec>,
    /// Index into [`ClothSpec::particles`] for each entry of [`MeshBuffer::vertices`].
    pub particle_of_vertex: Vec<u16>,
}

/// A cloth spring between two particles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClothLink {
    pub a: u16,
    pub b: u16,
    /// The link does not move this endpoint.
    pub a_fixed: bool,
    pub b_fixed: bool,
    pub rest_length: f32,
}

/// One source vertex of a cloth mesh, as skinned in the bind pose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClothParticle {
    pub p0: [f32; 3],
    pub p1: [f32; 3],
    pub joint0_weight: f32,
    pub joint_index0: u16,
    pub joint_index1: u16,
    /// Follows its joints instead of the simulation.
    pub locked: bool,
}

/// The cloth block of a skinned mesh whose third flag byte has bit 0x01.
#[derive(Debug, Clone, PartialEq)]
pub struct ClothSpec {
    /// Every source vertex, single-weight ones first.
    pub particles: Vec<ClothParticle>,
    pub adjacent: Vec<ClothLink>,
    pub diagonal: Vec<ClothLink>,
    pub adjacent_spring: f32,
    pub diagonal_spring: f32,
    /// Velocity kept from one step to the next.
    pub damping: f32,
    pub gravity: f32,
    /// Share of the actor's own displacement that the free particles do not follow.
    pub movement: f32,
    /// The skeleton collision spheres the cloth collides with, as indexes into
    /// [`crate::skel::collision_spheres`]. An index can repeat.
    pub collision_spheres: Vec<u16>,
}

#[derive(Debug, Clone)]
pub struct SkelMesh {
    pub id: DatId,
    pub meshes: Vec<MeshBuffer>,
    /// The byte that hides part classes on the whole actor. A cloth mesh hides none, so it holds 0.
    pub occlude_type: u8,
    /// Whole authored admission list, independent of vertex mapping and visibility.
    /// `None` identifies a resource subtype whose admission contract is unqualified.
    pub motion_membership: Option<Vec<u16>>,
}

/// Material diffuse of a skinned draw whose op carries no vertex colour, as a D3DCOLOR.
/// The actor material diffuse is 0.5; 0x80 is its nearest byte. The matching material
/// ambient is 1.0, which a per-vertex colour cannot express, so consumers must not take the
/// ambient term from this value.
pub const MATERIAL_DIFFUSE_COLOR: [u8; 4] = [0x80, 0x80, 0x80, 0x80];

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Cursor { data, pos: 0 }
    }
    fn next8(&mut self) -> u8 {
        let b = self.data[self.pos];
        self.pos += 1;
        b
    }
    fn next16(&mut self) -> u16 {
        let v = u16::from_le_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        v
    }
    fn next32(&mut self) -> u32 {
        let v = u32::from_le_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
        ]);
        self.pos += 4;
        v
    }
    fn next_f32(&mut self) -> f32 {
        f32::from_bits(self.next32())
    }
    fn next_vec3(&mut self) -> [f32; 3] {
        [self.next_f32(), self.next_f32(), self.next_f32()]
    }

    fn next_bgra(&mut self) -> [u8; 4] {
        let b = self.next8();
        let g = self.next8();
        let r = self.next8();
        let a = self.next8();
        [r, g, b, a]
    }

    fn next_string(&mut self, len: usize) -> String {
        let mut s = String::with_capacity(len);
        for _ in 0..len {
            s.push(self.next8() as char);
        }
        s
    }
}

struct MeshVertex {
    src: usize,
    u: f32,
    v: f32,
    color: [u8; 4],
}

pub fn parse(id: DatId, data: &[u8]) -> SkelMesh {
    let mut c = Cursor::new(data);

    let _f1 = c.next8();
    let _f2 = c.next8();
    let f3 = c.next8();
    let cloth_effect = (f3 & FLAG3_CLOTH_EFFECT) != 0;
    let use_joint_array = (f3 & FLAG3_USE_JOINT_ARRAY) != 0;
    let has_normals = !cloth_effect;

    let f4 = c.next8();
    let occlude_type = if cloth_effect { 0 } else { f4 };
    let f5 = c.next8();
    let symmetric = f5 == FLAG5_SYMMETRIC;
    let _f6 = c.next8();

    let instruction_offset = 2 * c.next32() as usize;
    let _mesh_count = c.next8();
    let _instr_count = c.next8();

    let joint_array_offset = 2 * c.next32() as usize;
    let num_joints = c.next16() as usize;

    let vertex_counts_offset = 2 * c.next32() as usize;
    let num_vertex_counts = c.next16();

    let vertex_joint_mapping_offset = 2 * c.next32() as usize;
    let _vertex_joint_mapping_count = c.next16();

    let vertex_data_offset = 2 * c.next32() as usize;
    let _vertex_data_size = c.next16();

    let _end_offset = 2 * c.next32() as usize;
    let _end_size = c.next16();

    let cloth_header = cloth_effect.then(|| parse_cloth_header(&mut c));

    c.pos = joint_array_offset;
    let mut palette = Vec::with_capacity(num_joints);
    for _ in 0..num_joints {
        palette.push(c.next16());
    }

    let resolve = |r: &JointRef| -> u16 {
        if use_joint_array {
            palette[r.index]
        } else {
            r.index as u16
        }
    };
    let resolve_flipped = |r: &JointRef| -> u16 {
        if use_joint_array {
            palette[r.flipped_index]
        } else {
            r.flipped_index as u16
        }
    };

    c.pos = vertex_counts_offset;
    debug_assert_eq!(num_vertex_counts, 2, "expected only 2 types of counts");
    let single_count = c.next16() as usize;
    let double_count = c.next16() as usize;
    let total = single_count + double_count;

    c.pos = vertex_joint_mapping_offset;
    let mut vertices: Vec<Vertex> = Vec::with_capacity(total);
    for _ in 0..single_count {
        let ref0 = unpack_joint_ref(c.next16());
        let joint_index0 = resolve(&ref0);
        let ref1 = unpack_joint_ref(c.next16());
        vertices.push(Vertex {
            p0: [0.0; 3],
            p1: [0.0; 3],
            n0: [0.0; 3],
            n1: [0.0; 3],
            joint0_weight: 1.0,
            joint1_weight: 0.0,
            joint_index0,
            joint_index1: 0,
            joint_ref0: ref0,
            joint_ref1: ref1,
        });
    }
    for _ in 0..double_count {
        let ref0 = unpack_joint_ref(c.next16());
        let joint_index0 = resolve(&ref0);
        let ref1 = unpack_joint_ref(c.next16());
        let joint_index1 = resolve(&ref1);
        vertices.push(Vertex {
            p0: [0.0; 3],
            p1: [0.0; 3],
            n0: [0.0; 3],
            n1: [0.0; 3],
            joint0_weight: 1.0,
            joint1_weight: 0.0,
            joint_index0,
            joint_index1,
            joint_ref0: ref0,
            joint_ref1: ref1,
        });
    }

    c.pos = vertex_data_offset;
    for v in vertices.iter_mut().take(single_count) {
        v.p0 = c.next_vec3();
        if has_normals {
            v.n0 = c.next_vec3();
        }
    }
    for v in vertices.iter_mut().skip(single_count).take(double_count) {
        v.p0[0] = c.next_f32();
        v.p1[0] = c.next_f32();
        v.p0[1] = c.next_f32();
        v.p1[1] = c.next_f32();
        v.p0[2] = c.next_f32();
        v.p1[2] = c.next_f32();
        v.joint0_weight = c.next_f32();
        v.joint1_weight = c.next_f32();
        if has_normals {
            v.n0[0] = c.next_f32();
            v.n1[0] = c.next_f32();
            v.n0[1] = c.next_f32();
            v.n1[1] = c.next_f32();
            v.n0[2] = c.next_f32();
            v.n1[2] = c.next_f32();
        }
    }

    let cloth_spec = cloth_header.as_ref().and_then(|header| {
        cloth_spec(data, header, &vertices, single_count).map(std::sync::Arc::new)
    });

    let build = |mesh_type: MeshType,
                 texture_name: &str,
                 render_properties: &RenderProperties,
                 has_vertex_color: bool,
                 records: &[MeshVertex],
                 out: &mut Vec<MeshBuffer>| {
        let normal: Vec<SkinVertex> = records
            .iter()
            .map(|mv| skin_vertex(&vertices[mv.src], mv))
            .collect();
        out.push(MeshBuffer {
            mesh_type,
            texture_name: texture_name.to_string(),
            render_properties: render_properties.clone(),
            has_vertex_color,
            vertices: normal,
            cloth: cloth_spec.as_ref().map(|spec| BufferCloth {
                spec: std::sync::Arc::clone(spec),
                particle_of_vertex: records.iter().map(|mv| mv.src as u16).collect(),
            }),
        });
        if symmetric {
            let mirrored: Vec<SkinVertex> = records
                .iter()
                .map(|mv| flip_vertex(&vertices[mv.src], mv, &resolve_flipped))
                .collect();
            out.push(MeshBuffer {
                mesh_type,
                texture_name: texture_name.to_string(),
                render_properties: render_properties.clone(),
                has_vertex_color,
                vertices: mirrored,
                cloth: None,
            });
        }
    };

    c.pos = instruction_offset;
    let mut meshes: Vec<MeshBuffer> = Vec::new();
    let mut texture_name = String::new();
    let mut render_properties = RenderProperties::default();
    let mut has_hair_class = false;
    let mut marked_from: Option<usize> = None;
    let mut marked_parts: Vec<std::ops::Range<usize>> = Vec::new();

    loop {
        let opcode = c.next16();
        match opcode {
            0xFFFF => break,
            crate::vos2::POLY_BLOCK_SPECULAR => {
                marked_parts.extend(marked_from.take().map(|from| from..meshes.len()));
                let (properties, part_mark) = read_render_properties(&mut c);
                render_properties = properties;
                has_hair_class |= HAIR_CLASSES.contains(&render_properties.display_type_flag);
                marked_from = (part_mark != 0).then_some(meshes.len());
            }
            0x8000 => texture_name = c.next_string(0x10),
            0x5453 => {
                let mv = parse_tri_strip(&mut c);
                build(
                    MeshType::Strip,
                    &texture_name,
                    &render_properties,
                    false,
                    &mv,
                    &mut meshes,
                );
            }
            0x0054 => {
                let mv = parse_tri_mesh(&mut c);
                build(
                    MeshType::Mesh,
                    &texture_name,
                    &render_properties,
                    false,
                    &mv,
                    &mut meshes,
                );
            }
            0x0043 => {
                let mv = parse_untextured_tri_mesh(&mut c);
                build(
                    MeshType::Mesh,
                    &texture_name,
                    &render_properties,
                    true,
                    &mv,
                    &mut meshes,
                );
            }
            0x4353 => {
                let mv = parse_single_color_untextured_tri_strip(&mut c);
                build(
                    MeshType::Strip,
                    &texture_name,
                    &render_properties,
                    true,
                    &mv,
                    &mut meshes,
                );
            }
            other => panic!("Unknown op-code [{other:#x}] @ {}", c.pos),
        }
    }
    marked_parts.extend(marked_from.map(|from| from..meshes.len()));
    if has_hair_class && !cloth_effect {
        for part in marked_parts.into_iter().flatten() {
            meshes[part].render_properties.display_type_flag = MARKED_HAIR_CLASS;
        }
    }

    SkelMesh {
        id,
        meshes,
        occlude_type,
        motion_membership: match f3 & 0x7f {
            0 => Some(palette),
            FLAG3_CLOTH_EFFECT => cloth_spec.as_deref().map(cloth_membership),
            _ => None,
        },
    }
}

/// The joints a cloth mesh's particles skin to. Its locked particles follow them, so the motion
/// that drives those joints must reach the cloth.
fn cloth_membership(spec: &ClothSpec) -> Vec<u16> {
    let mut joints = Vec::new();
    for particle in &spec.particles {
        let second = (particle.joint0_weight < 1.0).then_some(particle.joint_index1);
        for joint in std::iter::once(particle.joint_index0).chain(second) {
            if !joints.contains(&joint) {
                joints.push(joint);
            }
        }
    }
    joints
}

fn skin_vertex(src: &Vertex, mv: &MeshVertex) -> SkinVertex {
    SkinVertex {
        p0: src.p0,
        p1: src.p1,
        n0: src.n0,
        n1: src.n1,
        u: mv.u,
        v: mv.v,
        joint0_weight: src.joint0_weight,
        joint1_weight: src.joint1_weight,
        joint_index0: src.joint_index0,
        joint_index1: src.joint_index1,
        color: mv.color,
    }
}

fn flip_vertex<F: Fn(&JointRef) -> u16>(
    src: &Vertex,
    mv: &MeshVertex,
    resolve_flipped: &F,
) -> SkinVertex {
    SkinVertex {
        p0: flip_vector(src.p0, src.joint_ref0.flip_axis),
        p1: flip_vector(src.p1, src.joint_ref1.flip_axis),
        n0: flip_vector(src.n0, src.joint_ref0.flip_axis),
        n1: flip_vector(src.n1, src.joint_ref1.flip_axis),
        u: mv.u,
        v: mv.v,
        joint0_weight: src.joint0_weight,
        joint1_weight: src.joint1_weight,
        joint_index0: resolve_flipped(&src.joint_ref0),
        joint_index1: resolve_flipped(&src.joint_ref1),
        color: mv.color,
    }
}

fn flip_vector(orig: [f32; 3], flip_axis: u8) -> [f32; 3] {
    let mut v = orig;
    match flip_axis {
        1 => v[0] = -v[0],
        2 => v[1] = -v[1],
        3 => v[2] = -v[2],
        _ => {}
    }
    v
}

struct ClothHeader {
    locked_single: usize,
    locked_double: usize,
    link_offset: usize,
    adjacent_count: usize,
    diagonal_count: usize,
    adjacent_spring: f32,
    diagonal_spring: f32,
    damping: f32,
    gravity: f32,
    movement: f32,
    collision_offset: usize,
    collision_count: usize,
}

/// Bytes of one link record: two endpoint words and a rest length.
const CLOTH_LINK_BYTES: usize = 8;
/// An endpoint word with this bit names an endpoint that the link does not move.
const CLOTH_LINK_FIXED: u16 = 0x8000;

fn parse_cloth_header(c: &mut Cursor) -> ClothHeader {
    let locked_single = c.next16() as usize;
    let locked_double = c.next16() as usize;
    let link_offset = 2 * c.next32() as usize;
    let _link_words = c.next16();
    // Section sizes count 16-bit words; a link record is four of them.
    let adjacent_count = c.next16() as usize * 2 / CLOTH_LINK_BYTES;
    let diagonal_count = c.next16() as usize * 2 / CLOTH_LINK_BYTES;
    let adjacent_spring = c.next_f32();
    let diagonal_spring = c.next_f32();
    let damping = c.next_f32();
    let gravity = c.next_f32();
    let movement = c.next_f32();
    let collision_offset = 2 * c.next32() as usize;
    let collision_count = c.next16() as usize;
    ClothHeader {
        locked_single,
        locked_double,
        link_offset,
        adjacent_count,
        diagonal_count,
        adjacent_spring,
        diagonal_spring,
        damping,
        gravity,
        movement,
        collision_offset,
        collision_count,
    }
}

/// `None` when a link list runs past the mesh body or names a missing vertex.
fn cloth_spec(
    data: &[u8],
    header: &ClothHeader,
    vertices: &[Vertex],
    single_count: usize,
) -> Option<ClothSpec> {
    let read_links = |start: usize, count: usize| -> Option<Vec<ClothLink>> {
        let bytes = data.get(start..start.checked_add(count * CLOTH_LINK_BYTES)?)?;
        Some(
            bytes
                .as_chunks::<CLOTH_LINK_BYTES>()
                .0
                .iter()
                .map(|r| {
                    let a = u16::from_le_bytes([r[0], r[1]]);
                    let b = u16::from_le_bytes([r[2], r[3]]);
                    ClothLink {
                        a: a & !CLOTH_LINK_FIXED,
                        b: b & !CLOTH_LINK_FIXED,
                        a_fixed: a & CLOTH_LINK_FIXED != 0,
                        b_fixed: b & CLOTH_LINK_FIXED != 0,
                        rest_length: f32::from_le_bytes([r[4], r[5], r[6], r[7]]),
                    }
                })
                .collect(),
        )
    };
    let adjacent = read_links(header.link_offset, header.adjacent_count)?;
    let diagonal = read_links(
        header.link_offset + header.adjacent_count * CLOTH_LINK_BYTES,
        header.diagonal_count,
    )?;
    let in_range = |l: &ClothLink| usize::from(l.a.max(l.b)) < vertices.len();
    if !adjacent.iter().chain(&diagonal).all(in_range) {
        return None;
    }
    // Some chunks end one word short of the declared count, so keep the words that exist.
    let collision_end = header
        .collision_offset
        .checked_add(header.collision_count * 2)?
        .min(data.len());
    let collision_bytes = data.get(header.collision_offset..collision_end)?;
    let particles = vertices
        .iter()
        .enumerate()
        .map(|(i, v)| ClothParticle {
            p0: v.p0,
            p1: v.p1,
            joint0_weight: v.joint0_weight,
            joint_index0: v.joint_index0,
            joint_index1: v.joint_index1,
            locked: if i < single_count {
                i < header.locked_single
            } else {
                i - single_count < header.locked_double
            },
        })
        .collect();
    Some(ClothSpec {
        particles,
        adjacent,
        diagonal,
        adjacent_spring: header.adjacent_spring,
        diagonal_spring: header.diagonal_spring,
        damping: header.damping,
        gravity: header.gravity,
        movement: header.movement,
        collision_spheres: collision_bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&w| u16::from_le_bytes(w))
            .collect(),
    })
}

/// The material of a record and its part mark, see [`MARKED_HAIR_CLASS`].
fn read_render_properties(c: &mut Cursor) -> (RenderProperties, u16) {
    let t_factor = c.next_bgra();
    let _f0 = c.next_f32();
    let _f1 = c.next_f32();
    let flag0 = c.next8();
    let display_type = c.next8() & PART_CLASS_MASK;
    let flag2 = c.next8();
    let flag3 = c.next8();
    let ambient_multiplier = c.next_f32();
    let _unk0 = c.next32();
    let _unk1 = c.next32();
    let part_mark = c.next16();
    let _f4 = c.next_f32();
    let _unk3 = c.next16();
    let specular_highlight_power = c.next_f32();
    let specular_highlight_enabled = c.next_f32() != 0.0;
    let properties = RenderProperties {
        t_factor,
        specular_highlight_enabled,
        specular_highlight_power,
        display_type_flag: display_type,
        ambient_multiplier,
        flag0,
        flag2,
        flag3,
    };
    (properties, part_mark)
}

fn parse_tri_strip(c: &mut Cursor) -> Vec<MeshVertex> {
    let num_tri = c.next16() as usize;
    let mut out = Vec::with_capacity(num_tri + 2);

    let i0 = c.next16() as usize;
    let i1 = c.next16() as usize;
    let i2 = c.next16() as usize;
    let u0 = c.next_f32();
    let v0 = c.next_f32();
    let u1 = c.next_f32();
    let v1 = c.next_f32();
    let u2 = c.next_f32();
    let v2 = c.next_f32();
    out.push(MeshVertex {
        src: i0,
        u: u0,
        v: v0,
        color: MATERIAL_DIFFUSE_COLOR,
    });
    out.push(MeshVertex {
        src: i1,
        u: u1,
        v: v1,
        color: MATERIAL_DIFFUSE_COLOR,
    });
    out.push(MeshVertex {
        src: i2,
        u: u2,
        v: v2,
        color: MATERIAL_DIFFUSE_COLOR,
    });

    for _ in 1..num_tri {
        let idx = c.next16() as usize;
        let u = c.next_f32();
        let v = c.next_f32();
        out.push(MeshVertex {
            src: idx,
            u,
            v,
            color: MATERIAL_DIFFUSE_COLOR,
        });
    }
    out
}

fn parse_tri_mesh(c: &mut Cursor) -> Vec<MeshVertex> {
    let num_tri = c.next16() as usize;
    let mut out = Vec::with_capacity(num_tri * 3);
    for _ in 0..num_tri {
        let i0 = c.next16() as usize;
        let i1 = c.next16() as usize;
        let i2 = c.next16() as usize;
        let u0 = c.next_f32();
        let v0 = c.next_f32();
        let u1 = c.next_f32();
        let v1 = c.next_f32();
        let u2 = c.next_f32();
        let v2 = c.next_f32();
        out.push(MeshVertex {
            src: i0,
            u: u0,
            v: v0,
            color: MATERIAL_DIFFUSE_COLOR,
        });
        out.push(MeshVertex {
            src: i1,
            u: u1,
            v: v1,
            color: MATERIAL_DIFFUSE_COLOR,
        });
        out.push(MeshVertex {
            src: i2,
            u: u2,
            v: v2,
            color: MATERIAL_DIFFUSE_COLOR,
        });
    }
    out
}

fn parse_untextured_tri_mesh(c: &mut Cursor) -> Vec<MeshVertex> {
    let num_tri = c.next16() as usize;
    let mut out = Vec::with_capacity(num_tri * 3);
    for _ in 0..num_tri {
        let i0 = c.next16() as usize;
        let i1 = c.next16() as usize;
        let i2 = c.next16() as usize;
        let color = c.next_bgra();
        out.push(MeshVertex {
            src: i0,
            u: 0.0,
            v: 0.0,
            color,
        });
        out.push(MeshVertex {
            src: i1,
            u: 0.0,
            v: 0.0,
            color,
        });
        out.push(MeshVertex {
            src: i2,
            u: 0.0,
            v: 0.0,
            color,
        });
    }
    out
}

fn parse_single_color_untextured_tri_strip(c: &mut Cursor) -> Vec<MeshVertex> {
    let num_tri = c.next16() as usize;
    let mut out = Vec::with_capacity(num_tri + 2);
    let i0 = c.next16() as usize;
    let i1 = c.next16() as usize;
    let i2 = c.next16() as usize;
    let color = c.next_bgra();
    out.push(MeshVertex {
        src: i0,
        u: 0.0,
        v: 0.0,
        color,
    });
    out.push(MeshVertex {
        src: i1,
        u: 0.0,
        v: 0.0,
        color,
    });
    out.push(MeshVertex {
        src: i2,
        u: 0.0,
        v: 0.0,
        color,
    });
    for _ in 1..num_tri {
        let idx = c.next16() as usize;
        out.push(MeshVertex {
            src: idx,
            u: 0.0,
            v: 0.0,
            color,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::too_many_arguments)]
    struct HeaderSpec {
        f3: u8,
        f4: u8,
        f5: u8,
        instruction_words: u32,
        joint_array_words: u32,
        num_joints: u16,
        vertex_counts_words: u32,
        vertex_joint_mapping_words: u32,
        vertex_data_words: u32,
    }

    fn write_header(h: &HeaderSpec) -> Vec<u8> {
        let mut b = vec![0, 0, h.f3, h.f4, h.f5, 0];
        b.extend_from_slice(&h.instruction_words.to_le_bytes());
        b.push(0);
        b.push(0);
        b.extend_from_slice(&h.joint_array_words.to_le_bytes());
        b.extend_from_slice(&h.num_joints.to_le_bytes());
        b.extend_from_slice(&h.vertex_counts_words.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&h.vertex_joint_mapping_words.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&h.vertex_data_words.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b
    }

    fn pf(buf: &mut Vec<u8>, v: f32) {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    fn p16(buf: &mut Vec<u8>, v: u16) {
        buf.extend_from_slice(&v.to_le_bytes());
    }

    fn build_basic_body(f5_symmetric: u8, opcode: u16) -> Vec<u8> {
        let counts_off = 0x40usize;
        let mapping_off = 0x48usize;
        let vertex_data_off = 0x60usize;
        let instr_off = 0xC0usize;

        let h = HeaderSpec {
            f3: 0,
            f4: 7,
            f5: f5_symmetric,
            instruction_words: (instr_off / 2) as u32,
            joint_array_words: 0,
            num_joints: 0,
            vertex_counts_words: (counts_off / 2) as u32,
            vertex_joint_mapping_words: (mapping_off / 2) as u32,
            vertex_data_words: (vertex_data_off / 2) as u32,
        };
        let mut body = write_header(&h);
        body.resize(counts_off, 0);

        p16(&mut body, 1);
        p16(&mut body, 1);

        body.resize(mapping_off, 0);

        let single_ref0: u16 = (1u16 << 14) | (5u16 << 7) | 3u16;
        p16(&mut body, single_ref0);
        p16(&mut body, 0);

        let double_ref0: u16 = (2u16 << 14) | (6u16 << 7) | 2u16;
        let double_ref1: u16 = (3u16 << 14) | (8u16 << 7) | 4u16;
        p16(&mut body, double_ref0);
        p16(&mut body, double_ref1);

        body.resize(vertex_data_off, 0);

        for v in [1.0f32, 2.0, 3.0] {
            pf(&mut body, v);
        }
        for v in [0.0f32, 1.0, 0.0] {
            pf(&mut body, v);
        }

        for v in [10.0f32, 11.0, 20.0, 21.0, 30.0, 31.0] {
            pf(&mut body, v);
        }
        pf(&mut body, 0.6);
        pf(&mut body, 0.4);
        for v in [1.0f32, -1.0, 0.0, 0.0, 0.0, 0.0] {
            pf(&mut body, v);
        }

        body.resize(instr_off, 0);
        match opcode {
            0x5453 => {
                p16(&mut body, 0x5453);
                p16(&mut body, 1);
                p16(&mut body, 0);
                p16(&mut body, 1);
                p16(&mut body, 0);
                for _ in 0..6 {
                    pf(&mut body, 0.5);
                }
            }
            0x0054 => {
                p16(&mut body, 0x0054);
                p16(&mut body, 1);
                p16(&mut body, 0);
                p16(&mut body, 1);
                p16(&mut body, 0);
                for _ in 0..6 {
                    pf(&mut body, 0.25);
                }
            }
            0x0043 => {
                p16(&mut body, 0x0043);
                p16(&mut body, 1);
                p16(&mut body, 0);
                p16(&mut body, 1);
                p16(&mut body, 0);
                body.extend_from_slice(&[0x11, 0x22, 0x33, 0x44]);
            }
            0x4353 => {
                p16(&mut body, 0x4353);
                p16(&mut body, 1);
                p16(&mut body, 0);
                p16(&mut body, 1);
                p16(&mut body, 0);
                body.extend_from_slice(&[0xAA, 0xBB, 0xCC, 0xDD]);
            }
            _ => unreachable!(),
        }
        p16(&mut body, 0xFFFF);
        body
    }

    #[test]
    fn membership_survives_without_joint_mapping_or_visible_vertices() {
        let mut body = build_basic_body(0, 0x0054);
        let list_offset = body.len().next_multiple_of(2);
        body.resize(list_offset, 0);
        body[12..16].copy_from_slice(&((list_offset / 2) as u32).to_le_bytes());
        body[16..18].copy_from_slice(&3u16.to_le_bytes());
        for joint in [91u16, 0, 91] {
            p16(&mut body, joint);
        }
        // The instruction stream ends before any vertex is emitted.
        body[0xc0..0xc2].copy_from_slice(&0xffffu16.to_le_bytes());
        let mesh = parse(DatId::from_str("test"), &body);
        assert!(mesh.meshes.is_empty());
        assert_eq!(mesh.motion_membership, Some(vec![91, 0, 91]));
        body[2] = FLAG3_USE_JOINT_ARRAY;
        // No vertices use the short palette when the counts are zero.
        body[0x40..0x44].fill(0);
        assert_eq!(
            parse(DatId::from_str("test"), &body).motion_membership,
            mesh.motion_membership
        );
    }

    /// The part class that each record of a mesh gets, for records given as (class byte, part mark).
    fn part_classes(records: &[(u8, u16)]) -> Vec<u8> {
        const INSTRUCTIONS: usize = 0xC0;
        const RECORD_BYTES: usize = 0x2E;
        const CLASS_AT: usize = 2 + 13;
        const MARK_AT: usize = 2 + 28;
        let mut body = build_basic_body(0, 0x0054);
        let triangle = body[INSTRUCTIONS..body.len() - 2].to_vec();
        body.truncate(INSTRUCTIONS);
        for &(class, mark) in records {
            let mut record = [0u8; RECORD_BYTES];
            record[..2].copy_from_slice(&crate::vos2::POLY_BLOCK_SPECULAR.to_le_bytes());
            record[CLASS_AT] = class;
            record[MARK_AT..MARK_AT + 2].copy_from_slice(&mark.to_le_bytes());
            body.extend_from_slice(&record);
            body.extend_from_slice(&triangle);
        }
        p16(&mut body, 0xFFFF);
        parse(DatId::from_str("hh_h"), &body)
            .meshes
            .iter()
            .map(|part| part.render_properties.display_type_flag)
            .collect()
    }

    #[test]
    fn a_part_mark_moves_a_record_to_the_marked_hair_class() {
        assert_eq!(part_classes(&[(1, 0), (4, 0), (4, 1)]), [1, 4, 8]);
        assert_eq!(part_classes(&[(4, 1), (0, 1), (2, 0)]), [8, 8, 2]);
    }

    #[test]
    fn a_part_mark_needs_a_hair_class_in_the_mesh() {
        assert_eq!(part_classes(&[(5, 1), (0, 1)]), [5, 0]);
    }

    #[test]
    fn only_the_low_four_bits_name_the_part_class() {
        assert_eq!(part_classes(&[(0x35, 0)]), [5]);
    }

    #[test]
    fn unqualified_subtype_does_not_supply_empty_admission() {
        let mut body = build_basic_body(0, 0x0054);
        body[2] = 2;
        assert_eq!(
            parse(DatId::from_str("test"), &body).motion_membership,
            None
        );
    }

    #[test]
    fn next_bgra_returns_rgba() {
        let mut c = Cursor::new(&[0x11, 0x22, 0x33, 0x44]);
        assert_eq!(c.next_bgra(), [0x33, 0x22, 0x11, 0x44]);
    }

    #[test]
    fn next_string_keeps_nul_and_padding() {
        let mut bytes = b"tex\0".to_vec();
        bytes.resize(0x10, 0);
        let mut c = Cursor::new(&bytes);
        let s = c.next_string(0x10);
        assert_eq!(s.len(), 0x10);
        assert_eq!(&s[..3], "tex");
        assert_eq!(s.as_bytes()[3], 0);
        assert_eq!(c.pos, 0x10);
    }

    #[test]
    fn unpack_joint_ref_fields() {
        const INDEX: u16 = 0x05;
        const FLIPPED_INDEX: u16 = 0x0A;
        const FLIP_AXIS: u16 = 2;
        let data: u16 = (FLIP_AXIS << 14) | (FLIPPED_INDEX << 7) | INDEX;
        let r = unpack_joint_ref(data);
        assert_eq!(r.index, usize::from(INDEX));
        assert_eq!(r.flipped_index, usize::from(FLIPPED_INDEX));
        assert_eq!(r.flip_axis, FLIP_AXIS as u8);
    }

    #[test]
    fn single_and_double_vertex_decode() {
        let body = build_basic_body(0, 0x0054);
        let m = parse(DatId::from_str("0000"), &body);
        assert_eq!(m.occlude_type, 7);
        assert_eq!(m.meshes.len(), 1);
        let verts = &m.meshes[0].vertices;
        assert_eq!(verts.len(), 3);

        assert_eq!(verts[0].p0, [1.0, 2.0, 3.0]);
        assert_eq!(verts[0].joint0_weight, 1.0);
        assert_eq!(verts[0].joint1_weight, 0.0);
        assert_eq!(verts[0].joint_index0, 3);

        assert_eq!(verts[1].p0, [10.0, 20.0, 30.0]);
        assert_eq!(verts[1].p1, [11.0, 21.0, 31.0]);
        assert_eq!(verts[1].joint0_weight, 0.6);
        assert_eq!(verts[1].joint1_weight, 0.4);
        assert_eq!(verts[1].joint_index0, 2);
        assert_eq!(verts[1].joint_index1, 4);
    }

    #[test]
    fn symmetric_doubles_buffers_and_mirrors() {
        let body = build_basic_body(1, 0x0054);
        let m = parse(DatId::from_str("0000"), &body);
        assert_eq!(m.meshes.len(), 2);

        let normal = &m.meshes[0].vertices;
        let mirror = &m.meshes[1].vertices;

        assert_eq!(normal[0].p0, [1.0, 2.0, 3.0]);
        assert_eq!(mirror[0].p0, [-1.0, 2.0, 3.0]);
        assert_eq!(mirror[0].joint_index0, 5);

        assert_eq!(normal[1].p0, [10.0, 20.0, 30.0]);
        assert_eq!(mirror[1].p0, [10.0, -20.0, 30.0]);
        assert_eq!(mirror[1].p1, [11.0, 21.0, -31.0]);
        assert_eq!(mirror[1].joint_index0, 6);
        assert_eq!(mirror[1].joint_index1, 8);

        assert_eq!(mirror[1].joint0_weight, 0.6);
        assert_eq!(mirror[1].joint1_weight, 0.4);
    }

    #[test]
    fn tri_strip_count() {
        let body = build_basic_body(0, 0x5453);
        let m = parse(DatId::from_str("0000"), &body);

        assert_eq!(m.meshes[0].mesh_type, MeshType::Strip);
        assert_eq!(m.meshes[0].vertices.len(), 3);
        assert_eq!(m.meshes[0].vertices[0].u, 0.5);
    }

    #[test]
    fn tri_mesh_count() {
        let body = build_basic_body(0, 0x0054);
        let m = parse(DatId::from_str("0000"), &body);

        assert_eq!(m.meshes[0].mesh_type, MeshType::Mesh);
        assert_eq!(m.meshes[0].vertices.len(), 3);
    }

    #[test]
    fn textured_ops_fall_back_to_the_material_colour() {
        for op in [0x5453, 0x0054] {
            let m = parse(DatId::from_str("0000"), &build_basic_body(0, op));
            assert!(!m.meshes[0].has_vertex_color, "op {op:#x}");
            for v in &m.meshes[0].vertices {
                assert_eq!(v.color, MATERIAL_DIFFUSE_COLOR, "op {op:#x}");
            }
        }
    }

    #[test]
    fn untextured_ops_supply_vertex_colour() {
        for op in [0x0043, 0x4353] {
            let m = parse(DatId::from_str("0000"), &build_basic_body(0, op));
            assert!(m.meshes[0].has_vertex_color, "op {op:#x}");
        }
    }

    #[test]
    fn untextured_tri_mesh_carries_bgra() {
        let body = build_basic_body(0, 0x0043);
        let m = parse(DatId::from_str("0000"), &body);
        assert_eq!(m.meshes[0].mesh_type, MeshType::Mesh);
        assert_eq!(m.meshes[0].vertices.len(), 3);

        assert_eq!(m.meshes[0].vertices[0].color, [0x33, 0x22, 0x11, 0x44]);
        assert_eq!(m.meshes[0].vertices[0].u, 0.0);
    }

    #[test]
    fn single_color_untextured_tri_strip_carries_bgra() {
        let body = build_basic_body(0, 0x4353);
        let m = parse(DatId::from_str("0000"), &body);
        assert_eq!(m.meshes[0].mesh_type, MeshType::Strip);
        assert_eq!(m.meshes[0].vertices.len(), 3);

        for v in &m.meshes[0].vertices {
            assert_eq!(v.color, [0xCC, 0xBB, 0xAA, 0xDD]);
        }
    }
}
