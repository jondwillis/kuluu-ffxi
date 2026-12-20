use crate::particle_gen::WEIGHTED_MESH_WEIGHTS;

#[derive(Clone, Debug)]
pub struct Pose {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
}

#[derive(Clone, Debug)]
pub struct WeightedMesh {
    pub texture: (String, String),
    pub poses: Vec<Pose>,
    pub corners: Vec<(usize, usize)>,
    pub uvs: Vec<[f32; 2]>,
    pub colors: Vec<[u8; 4]>,
}

/// The 16 raw texture name bytes of a weighted mesh chunk.
pub fn raw_texture_name(body: &[u8]) -> Option<[u8; 16]> {
    body.get(16..32)?.try_into().ok()
}

impl WeightedMesh {
    pub fn parse(body: &[u8]) -> Option<Self> {
        let word = |offset| {
            Some(u16::from_le_bytes(body.get(offset..offset + 2)?.try_into().ok()?) as usize)
        };
        let pose_count = (*body.get(2)? & 0x7f) as usize;
        if !(1..=WEIGHTED_MESH_WEIGHTS).contains(&pose_count) {
            return None;
        }
        let position_count = word(4)?;
        let normal_count = word(6)?;
        let index_offset = (usize::from(*body.get(3)?) << 16) | word(8)?;
        let corners = word(10)? * 3;
        let color_offset = word(12)?;
        let uv_low = word(14)?;
        let uv_offset = uv_low + if uv_low <= color_offset { 65536 } else { 0 };
        if corners == 0 {
            return None;
        }
        let token = |bytes: &[u8]| {
            String::from_utf8_lossy(bytes)
                .trim_matches([' ', '\0'])
                .to_owned()
        };
        let texture = (token(body.get(16..24)?), token(body.get(24..32)?));
        let mut poses = Vec::new();
        let mut cursor = 32;
        for _ in 0..pose_count {
            let xyz = body.get(cursor..cursor + position_count * 12)?;
            cursor += xyz.len();
            let normals = body.get(cursor..cursor + normal_count * 4)?;
            cursor += normals.len();
            let positions = xyz
                .as_chunks::<12>()
                .0
                .iter()
                .map(|row| {
                    std::array::from_fn(|i| {
                        f32::from_le_bytes(row[i * 4..i * 4 + 4].try_into().unwrap())
                    })
                })
                .collect();
            let normals = normals
                .as_chunks::<4>()
                .0
                .iter()
                .map(|row| {
                    let packed = i32::from_le_bytes(*row);
                    std::array::from_fn(|i| ((packed << (22 - 10 * i)) >> 22) as f32 / 512.0)
                })
                .collect();
            poses.push(Pose { positions, normals });
        }
        let indices = (0..corners)
            .map(|i| {
                let pos = word(index_offset + i * 2)?;
                let normal = word(index_offset + (corners + i) * 2)?;
                (pos < position_count && normal < normal_count).then_some((pos, normal))
            })
            .collect::<Option<Vec<_>>>()?;
        let colors = body
            .get(color_offset..color_offset + corners * 4)?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&[b, g, r, a]| [r, g, b, a])
            .collect();
        let uvs = body
            .get(uv_offset..uv_offset + corners * 8)?
            .as_chunks::<8>()
            .0
            .iter()
            .map(|row| {
                std::array::from_fn(|i| {
                    f32::from_le_bytes(row[i * 4..i * 4 + 4].try_into().unwrap())
                })
            })
            .collect();
        Some(Self {
            texture,
            poses,
            corners: indices,
            colors,
            uvs,
        })
    }
}
