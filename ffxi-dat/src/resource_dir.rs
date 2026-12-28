use crate::chunk::{walk_tree, ChunkNode};
use crate::cib::{Cib, MountSeats};
use crate::datid::DatId;
use crate::fixed_light::{FixedLight, ModelOutline};
use crate::kind::ChunkKind;
use crate::scheduler::Scheduler;
use crate::skel::{self, Skeleton};
use crate::skel_anim::{self, SkeletonAnimation};
use crate::skel_mesh::{self, SkelMesh};

pub struct ResourceDir {
    bytes: Vec<u8>,
}

impl ResourceDir {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        ResourceDir { bytes }
    }

    fn tree(&self) -> ChunkNode<'_> {
        walk_tree(&self.bytes)
    }

    pub fn collect_skeletons(&self) -> Vec<Skeleton> {
        let root = self.tree();
        let mut out = Vec::new();
        collect(&root, ChunkKind::Bone as u8, &mut |node| {
            out.push(skel::parse(
                DatId::from_name(&node.chunk.name),
                node.chunk.data,
            ));
        });
        out
    }

    /// The collision spheres of the first skeleton; empty when there is none.
    pub fn first_collision_spheres(&self) -> Vec<skel::CollisionSphere> {
        let root = self.tree();
        let mut out = None;
        collect(&root, ChunkKind::Bone as u8, &mut |node| {
            out.get_or_insert_with(|| skel::collision_spheres(node.chunk.data));
        });
        out.unwrap_or_default()
    }

    pub fn collect_skel_meshes(&self) -> Vec<SkelMesh> {
        let root = self.tree();
        let mut out = Vec::new();
        collect(&root, ChunkKind::VertexOs2 as u8, &mut |node| {
            out.push(skel_mesh::parse(
                DatId::from_name(&node.chunk.name),
                node.chunk.data,
            ));
        });
        out
    }

    pub fn collect_animations(&self) -> Vec<SkeletonAnimation> {
        let root = self.tree();
        let mut out = Vec::new();
        collect(&root, ChunkKind::AnimMo2 as u8, &mut |node| {
            out.push(skel_anim::parse(
                DatId::from_name(&node.chunk.name),
                node.chunk.data,
            ));
        });
        out
    }

    /// The ids of the motion chunks, without decoding their key frames.
    pub fn animation_ids(&self) -> Vec<DatId> {
        let root = self.tree();
        let mut out = Vec::new();
        collect(&root, ChunkKind::AnimMo2 as u8, &mut |node| {
            out.push(DatId::from_name(&node.chunk.name));
        });
        out
    }

    pub fn find_animations_matching(&self, query: &DatId) -> Vec<SkeletonAnimation> {
        self.collect_animations()
            .into_iter()
            .filter(|a| a.id.parameterized_match(query))
            .collect()
    }

    /// All scheduler chunks in this dir that parse cleanly.
    pub fn collect_schedulers(&self) -> Vec<Scheduler> {
        self.collect_schedulers_with_rejections().0
    }

    /// `collect_schedulers` plus the chunks whose parse was rejected (name + reason), so a
    /// consumer can report them instead of silently degrading.
    pub fn collect_schedulers_with_rejections(&self) -> (Vec<Scheduler>, Vec<RejectedRoutine>) {
        let root = self.tree();
        let mut out = Vec::new();
        let mut rejected = Vec::new();
        collect_in_dir(
            &root,
            crate::scheduler::NO_LOCAL_DIR,
            ChunkKind::Scheduler as u8,
            &mut |dir, node| match Scheduler::parse_in_dir(dir, node.chunk.name, node.chunk.data) {
                Ok(s) => out.push(s),
                Err(e) => rejected.push(RejectedRoutine {
                    name: node.chunk.name,
                    reason: e.to_string(),
                }),
            },
        );
        (out, rejected)
    }

    /// The model's Info, merged over every Info chunk ([`Cib::merged`]).
    pub fn merged_cib(&self) -> Option<Cib> {
        merged_cib(&self.tree())
    }

    /// The seats of a mount model. `None` for every other model.
    pub fn mount_seats(&self) -> Option<MountSeats> {
        let mut seats = None;
        collect(&self.tree(), ChunkKind::Cib as u8, &mut |node| {
            if node.chunk.name == crate::cib::MOUNT_SEATS_NAME {
                seats = seats.or_else(|| MountSeats::parse(node.chunk.data));
            }
        });
        seats
    }

    /// Whether the model carries a kind 0x5E chunk, also one that holds no outline or light rule.
    pub fn has_blur_chunk(&self) -> bool {
        let mut found = false;
        collect(&self.tree(), ChunkKind::Blur as u8, &mut |_| found = true);
        found
    }

    /// The outline list of the first kind 0x5E chunk, when the model carries one.
    pub fn first_outline(&self) -> Option<ModelOutline> {
        let root = self.tree();
        let mut first = None;
        collect(&root, ChunkKind::Blur as u8, &mut |node| {
            first.get_or_insert_with(|| ModelOutline::parse(node.chunk.data));
        });
        first.flatten()
    }

    /// The lighting rule of the first kind 0x5E chunk, when the model carries one.
    pub fn first_fixed_light(&self) -> Option<FixedLight> {
        let root = self.tree();
        let mut found = None;
        collect(&root, ChunkKind::Blur as u8, &mut |node| {
            if found.is_none() {
                found = FixedLight::parse(node.chunk.data);
            }
        });
        found
    }
}

/// A scheduler chunk seen in a DAT walk whose parse was rejected: its 4-byte name and why
/// parse failed. Kept out of `collect_schedulers`'s output so CLIP_WARN can tell "the routine
/// is there but broken" (routine_seq_load_error) apart from "the model ships no such routine
/// at all" (routine_not_found).
#[derive(Debug, Clone, PartialEq)]
pub struct RejectedRoutine {
    pub name: [u8; 4],
    pub reason: String,
}

/// The Info of the model in `tree`, merged over every Info chunk ([`Cib::merged`]). A mount's
/// [`MountSeats`] chunk has its own layout and is no part of it.
pub fn merged_cib(tree: &ChunkNode<'_>) -> Option<Cib> {
    let mut infos = Vec::new();
    collect(tree, ChunkKind::Cib as u8, &mut |node| {
        infos.push((node.chunk.name, node.chunk.data));
    });
    Cib::merged(infos)
}

fn collect<'a>(node: &ChunkNode<'a>, kind: u8, visit: &mut dyn FnMut(&ChunkNode<'a>)) {
    if node.chunk.kind == kind {
        visit(node);
    }
    for child in &node.children {
        collect(child, kind, visit);
    }
}

// Visits each matching chunk together with the name of the nearest enclosing Directory (0x01)
// chunk — XIM's `localDir`, the first scope a routine's ids resolve against.
pub fn collect_in_dir<'a>(
    node: &ChunkNode<'a>,
    dir: [u8; 4],
    kind: u8,
    visit: &mut dyn FnMut([u8; 4], &ChunkNode<'a>),
) {
    if node.chunk.kind == kind {
        visit(dir, node);
    }
    let child_dir = if node.chunk.kind == ChunkKind::Rmp as u8 {
        node.chunk.name
    } else {
        dir
    };
    for child in &node.children {
        collect_in_dir(child, child_dir, kind, visit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth_chunk(name: &[u8; 4], kind: u8, body: &[u8]) -> Vec<u8> {
        let total = 16 + body.len();
        let padded = total.div_ceil(16) * 16;
        let pad = padded - total;
        let size_units = (padded / 16) as u32;
        let value = (size_units << 7) | (kind as u32 & crate::chunk::CHUNK_KIND_MASK);
        let mut out = Vec::with_capacity(padded);
        out.extend_from_slice(name);
        out.extend_from_slice(&value.to_le_bytes());
        out.extend(std::iter::repeat_n(0u8, 8));
        out.extend_from_slice(body);
        out.extend(std::iter::repeat_n(0u8, pad));
        out
    }

    fn minimal_skeleton_body() -> Vec<u8> {
        let mut body = vec![0u8; 0x04];
        body[0x02] = 0;
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0xFFFFu16.to_le_bytes());
        body.extend_from_slice(&0xCDCDCDCDu32.to_le_bytes());
        body
    }

    fn minimal_anim_body() -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1.0f32.to_le_bytes());
        b
    }

    fn minimal_mesh_body() -> Vec<u8> {
        let counts = 0x20usize;
        let mapping = 0x28usize;
        let vdata = 0x30usize;
        let instr = 0x40usize;
        let mut b = Vec::new();
        b.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        b.extend_from_slice(&((instr / 2) as u32).to_le_bytes());
        b.extend_from_slice(&[0, 0]);
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&((counts / 2) as u32).to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&((mapping / 2) as u32).to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&((vdata / 2) as u32).to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.resize(counts, 0);
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.resize(instr, 0);
        b.extend_from_slice(&0xFFFFu16.to_le_bytes());
        b
    }

    fn build_dat() -> Vec<u8> {
        let mut dat = synth_chunk(b"file", ChunkKind::Rmp as u8, &[]);
        dat.extend(synth_chunk(
            b"skel",
            ChunkKind::Bone as u8,
            &minimal_skeleton_body(),
        ));
        dat.extend(synth_chunk(
            b"mesh",
            ChunkKind::VertexOs2 as u8,
            &minimal_mesh_body(),
        ));
        dat.extend(synth_chunk(
            b"idl0",
            ChunkKind::AnimMo2 as u8,
            &minimal_anim_body(),
        ));
        dat.extend(synth_chunk(
            b"run0",
            ChunkKind::AnimMo2 as u8,
            &minimal_anim_body(),
        ));
        dat.extend(synth_chunk(b"end\0", ChunkKind::Terminate as u8, &[]));
        dat
    }

    fn synth_scheduler_body(motion_clip: &[u8; 4]) -> Vec<u8> {
        let mut b = vec![0u8; SCHEDULER_HEADER_LEN_TEST];

        b.push(0x05);
        b.push(0x0a);
        b.extend_from_slice(&[0, 0]);
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(motion_clip);

        b.resize(SCHEDULER_HEADER_LEN_TEST + 40, 0);
        b
    }

    const SCHEDULER_HEADER_LEN_TEST: usize = crate::scheduler::SCHEDULER_HEADER_LEN;

    fn build_dat_with_routines() -> Vec<u8> {
        let mut dat = synth_chunk(b"file", ChunkKind::Rmp as u8, &[]);
        dat.extend(synth_chunk(
            b"ati0",
            ChunkKind::Scheduler as u8,
            &synth_scheduler_body(b"at0?"),
        ));

        let cib_body: [u8; crate::cib::CIB_LEN] = [0, 0, 0, 2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        dat.extend(synth_chunk(b"cib0", ChunkKind::Cib as u8, &cib_body));
        dat.extend(synth_chunk(b"end\0", ChunkKind::Terminate as u8, &[]));
        dat
    }

    #[test]
    fn collects_all_types() {
        let dir = ResourceDir::from_bytes(build_dat());
        assert_eq!(dir.collect_skeletons().len(), 1);
        assert_eq!(dir.collect_skel_meshes().len(), 1);
        assert_eq!(dir.collect_animations().len(), 2);
    }

    #[test]
    fn collect_schedulers_and_cib() {
        let dir = ResourceDir::from_bytes(build_dat_with_routines());
        let scheds = dir.collect_schedulers();
        assert_eq!(scheds.len(), 1);
        assert_eq!(&scheds[0].name, b"ati0");

        let motion = scheds[0]
            .stages
            .iter()
            .find(|t| t.stage.kind == crate::scheduler::StageKind::Motion)
            .expect("motion stage");
        assert_eq!(&motion.stage.id, b"at0?");

        let cib = dir.merged_cib().expect("cib");
        assert_eq!(cib.motion_index, 2);
        assert_eq!(cib.motion_option, 1);
    }

    /// The files the NPC model ids 0..4700 name: the four ranges of the model-to-file rule.
    const NPC_MODEL_FILES: [std::ops::Range<u32>; 4] = [
        1300..2800,
        51_795..53_295,
        99_907..100_407,
        101_739..102_939,
    ];

    fn read_file(root: &crate::archive::DatRoot, file_id: u32) -> Option<ResourceDir> {
        let loc = root.resolve(file_id).ok()?;
        let bytes = std::fs::read(loc.path_under(root)).ok()?;
        Some(ResourceDir::from_bytes(bytes))
    }

    /// Every Info chunk of a model alone, in file order, without a mount's seats.
    fn info_chunks(dir: &ResourceDir) -> Vec<Cib> {
        crate::chunk::walk(dir.bytes())
            .flatten()
            .filter(|chunk| {
                chunk.kind == ChunkKind::Cib as u8 && chunk.name != crate::cib::MOUNT_SEATS_NAME
            })
            .filter_map(|chunk| Cib::parse(chunk.name, chunk.data).ok())
            .collect()
    }

    // Retail-byte guard (skips without an install). Kupipi's model holds five Info chunks: the
    // footstep material is in the second and the scale and movement byte are in the last
    // (docs/ripple-actor-gate-and-large-fade-radius-static-implement-084c-w382-20261225.json).
    #[test]
    fn real_dat_kupipi_info_comes_from_its_later_chunks() {
        use crate::cib::{MovementType, CIB_UNSET};
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let dir = read_file(&root, 99_909).expect("Kupipi model DAT");
        let chunks = info_chunks(&dir);
        assert_eq!(chunks.len(), 5);
        assert_eq!(chunks[0].scale, [CIB_UNSET; 4]);
        assert_eq!(chunks[0].footstep_material, CIB_UNSET);
        assert_eq!(chunks[0].movement_type, MovementType::Unset);

        let info = dir.merged_cib().expect("Kupipi carries Info chunks");
        assert_eq!(info.scale, [82, 87, 92, 0]);
        assert_eq!((info.footstep_material, info.footstep_size), (1, 0));
        assert_eq!(info.movement_type, MovementType::Walking);
        assert_eq!(info.motion_index, 4);
        assert_eq!(info.standard_joint, Some(113));
        assert_eq!(info.body_armour_waist, 2);
    }

    // Retail-byte guard (skips without an install) over game 30261102_0, the baseline that
    // `scripts/cargo.py` selects: 264 of its 2733 NPC models with an Info chunk take a scale
    // byte from a later chunk. Three of them are mounts 12, 24 and 36, whose first chunk is
    // `moun`, which the merge skips. A model with one chunk reads exactly that chunk.
    #[test]
    fn real_dat_264_npc_models_set_their_scale_in_a_later_info_chunk() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let (mut models, mut one_chunk, mut later_scale) = (0, 0, 0);
        for file_id in NPC_MODEL_FILES.into_iter().flatten() {
            let Some(dir) = read_file(&root, file_id) else {
                continue;
            };
            let chunks = info_chunks(&dir);
            let merged = dir.merged_cib();
            let Some(first) = chunks.first() else {
                assert_eq!(merged, None, "file {file_id}");
                continue;
            };
            models += 1;
            let merged = merged.expect("an Info chunk gives a merged view");
            if chunks.len() == 1 {
                one_chunk += 1;
                assert_eq!(merged, *first, "file {file_id}");
            }
            if merged.scale != first.scale {
                later_scale += 1;
            }
        }
        assert_eq!((models, one_chunk, later_scale), (2733, 2429, 261));
    }

    /// A scheduler chunk whose parse fails must not vanish silently: the clean set keeps only
    /// what parsed, and the rejection carries the chunk name plus why parse failed.
    #[test]
    fn collect_schedulers_reports_rejected_chunks() {
        let mut dat = synth_chunk(b"file", ChunkKind::Rmp as u8, &[]);
        dat.extend(synth_chunk(
            b"ati0",
            ChunkKind::Scheduler as u8,
            &synth_scheduler_body(b"at0?"),
        ));
        dat.extend(synth_chunk(b"bad1", ChunkKind::Scheduler as u8, &[0u8; 4]));
        dat.extend(synth_chunk(b"end\0", ChunkKind::Terminate as u8, &[]));

        let dir = ResourceDir::from_bytes(dat);
        assert_eq!(dir.collect_schedulers().len(), 1);

        let (scheds, rejected) = dir.collect_schedulers_with_rejections();
        assert_eq!(scheds.len(), 1);
        assert_eq!(&scheds[0].name, b"ati0");
        assert_eq!(rejected.len(), 1);
        assert_eq!(rejected[0].name, *b"bad1");
        assert!(
            rejected[0].reason.contains("truncated chunk"),
            "the rejection names the parse failure: {}",
            rejected[0].reason
        );
    }

    // research/xim EffectRoutineInstance.kt appendChildSequences — a routine's ids resolve against the chunk
    // directory it lives in first. Retail reuses generator names across directories (ROM/0/0.DAT
    // has several `g010`), so the directory has to travel with the parsed stages.
    #[test]
    fn scheduler_stages_carry_their_enclosing_directory() {
        let mut dat = synth_chunk(b"file", ChunkKind::Rmp as u8, &[]);
        dat.extend(synth_chunk(b"hit1", ChunkKind::Rmp as u8, &[]));
        dat.extend(synth_chunk(
            b"hit1",
            ChunkKind::Scheduler as u8,
            &synth_scheduler_body(b"at0?"),
        ));
        dat.extend(synth_chunk(b"end\0", ChunkKind::Terminate as u8, &[]));
        dat.extend(synth_chunk(b"end\0", ChunkKind::Terminate as u8, &[]));

        let scheds = ResourceDir::from_bytes(dat).collect_schedulers();
        assert_eq!(scheds.len(), 1);
        assert!(!scheds[0].stages.is_empty());
        for t in &scheds[0].stages {
            assert_eq!(&t.stage.local_dir, b"hit1");
        }
    }

    #[test]
    fn find_animations_matching_parameterized() {
        let dir = ResourceDir::from_bytes(build_dat());
        let idl = dir.find_animations_matching(&DatId::from_str("idl?"));
        assert_eq!(idl.len(), 1);
        assert_eq!(idl[0].id.as_str(), "idl0");

        let run = dir.find_animations_matching(&DatId::from_str("run?"));
        assert_eq!(run.len(), 1);
        assert_eq!(run[0].id.as_str(), "run0");

        let exact = dir.find_animations_matching(&DatId::from_str("idl0"));
        assert_eq!(exact.len(), 1);
        let none = dir.find_animations_matching(&DatId::from_str("idl1"));
        assert!(none.is_empty());
    }
}
