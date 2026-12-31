//! The parsed content of an action or effect DAT, and the global effect directory that every
//! routine falls back to.
//!
//! [`parse_action_tree`] walks one DAT's chunk tree into its schedulers, an [`ActionAssets`]
//! set and its camera routes. The assets are keyed by name and by (directory, name), because
//! chunk names are only unique inside one directory.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bevy::prelude::*;
use ffxi_dat::generator::Generator;
use ffxi_dat::kind::ChunkKind;
use ffxi_dat::scheduler::{Scheduler, StageKind};
use ffxi_dat::sep::Sep;

pub mod routine_tree;
pub use routine_tree::RoutineTree;
#[cfg(not(target_arch = "wasm32"))]
mod texture_links;
#[cfg(not(target_arch = "wasm32"))]
pub use texture_links::{TextureLink, TextureLinks};
pub mod unnamed;
pub use unnamed::{UnnamedResources, NO_NAME};

// research/xim poc/MainTool.kt resourceDependenciesLoaded systemEffects — ROM/0/0.DAT is loaded as XIM's `GlobalDirectory`, the
// system-effect resource dir every routine falls back to (the cast aura `ner1` and its `stbk`
// stop live there, not in the caster's DAT). `DatRoot::resolve(0)` yields exactly that file.
pub const GLOBAL_EFFECT_DIR_FILE_ID: u32 = 0;

// Install layouts whose VTABLE spreads the shared effect directories across ROM subdirectories
// keep a second half of that tree at id 216 (ROM/1/0.DAT) — `syst/effe`, home of the campfire
// flame sheets (`hi12`) zone generators link. Both halves load into one asset tier.
pub const GLOBAL_EFFECT_DIR_SECONDARY_FILE_ID: u32 = 216;

// The level-up effect DAT (s2c 0x029 BATTLE_MESSAGE msg_num=9): its type-0x01 marker is `lvup`,
// but the routine itself is named `main` — the effect-DAT pattern spell effects run, not a
// named-routine lookup. The sibling lvdw lives in ROM/13/34.DAT (file id 3309).
// docs/level-up-presentation-reference-observations-20261207.md
pub const LEVEL_UP_EFFECT_DAT_ID: u32 = 3310;

#[derive(Resource, Default)]
pub struct GlobalEffectDir {
    pub schedulers: Vec<Scheduler>,
    pub assets: ActionAssets,
    /// ROM/0/0.DAT's folder tree, the global scope of a zone generator's resource links
    /// (`crate::mesh_link`). `None` when the file could not be read.
    #[cfg(not(target_arch = "wasm32"))]
    pub resource_tree: Option<Arc<crate::mesh_link::DatResourceTree>>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MmbMeshPart {
    pub texture_name: String,
    pub index_count: usize,
}

// A zone-spray generator (e.g. Bastok "abuk", Port Windurst "rivsea") links an MMB
// mesh by its 4-byte DatId, not a D3M. Flattened here to sprite geometry so the
// particle sim can build a SpriteTemplate without re-parsing the MMB.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Default)]
pub struct MmbSpriteMesh {
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    // Stage 0's D argument per `positions` entry, raw D3DCOLOR byte/255 — DoD3mDraw runs its
    // tables against the un-doubled upload colour (unlike the D3m path, whose /128 normalise
    // folds stage 0's MODULATE2X in), so ffxi_particle.wesl's MMB tables expect this scale.
    pub colors: Vec<[f32; 4]>,
    /// Per `positions` entry, for elements drawn with D3D lighting.
    pub normals: Vec<[f32; 3]>,

    pub texture_name: String,
    /// The index runs of [`Self::indices`], in model order. Adjacent models that name the same
    /// texture share one run.
    pub parts: Vec<MmbMeshPart>,
    /// Half the model-local bounding box from the MMB header, zero when the header has none.
    /// Its length is the radius the particle distance fade adds to the camera distance.
    pub bounds_half_extent: [f32; 3],
}

#[derive(Component, Debug, Clone, Default)]
pub struct ActionAssets {
    pub generators: HashMap<[u8; 4], Generator>,
    #[cfg(not(target_arch = "wasm32"))]
    pub d3ms: HashMap<[u8; 4], ffxi_dat::d3m::D3m>,
    /// The same meshes keyed by (containing directory, name), the tier a generator's linked
    /// mesh resolves against before the flat, last-writer-wins map.
    #[cfg(not(target_arch = "wasm32"))]
    pub d3ms_by_dir: HashMap<([u8; 4], [u8; 4]), ffxi_dat::d3m::D3m>,
    #[cfg(not(target_arch = "wasm32"))]
    pub mmbs: HashMap<[u8; 4], MmbSpriteMesh>,
    // SpriteSheet (0x0E) particle meshes, keyed by the 0x21 chunk DatId a generator's
    // mesh_id references (e.g. Poison's `fir ` → 0x21 `fir`).
    #[cfg(not(target_arch = "wasm32"))]
    pub sprite_sheets: HashMap<[u8; 4], ffxi_dat::sprite_sheet::ParticleSpriteSheet>,
    #[cfg(not(target_arch = "wasm32"))]
    pub sprite_sheets_by_dir:
        HashMap<([u8; 4], [u8; 4]), ffxi_dat::sprite_sheet::ParticleSpriteSheet>,
    pub seps: HashMap<[u8; 4], Sep>,
    pub animations: Vec<ffxi_dat::skel_anim::SkeletonAnimation>,
    #[cfg(not(target_arch = "wasm32"))]
    pub images: HashMap<[u8; 4], ffxi_dat::texture::DecodedTexture>,
    // Img chunks keyed by their INTERNAL name (bytes 0x09..0x11), which is what an
    // MMB model's texture_name references — distinct from the Img chunk's DatId.
    #[cfg(not(target_arch = "wasm32"))]
    pub images_by_name: HashMap<String, ffxi_dat::texture::DecodedTexture>,
    // Img chunks keyed by their fully qualified (namespace, local) name pair — the tier a
    // 0x21 sprite sheet's own 16-byte name field resolves against.
    #[cfg(not(target_arch = "wasm32"))]
    pub images_by_qualified_name: HashMap<(String, String), ffxi_dat::texture::DecodedTexture>,
    /// The texture each mesh, sprite-sheet and weighted-mesh chunk binds, by the reference
    /// name resolver. [`ActionAssets::mesh_texture`] reads it.
    #[cfg(not(target_arch = "wasm32"))]
    pub texture_links: TextureLinks,
    pub emitters: HashMap<[u8; 4], ffxi_dat::generator::ParticleEmitter>,
    pub particle_defs: HashMap<[u8; 4], ffxi_dat::particle_gen::ParticleGeneratorDef>,
    /// Point-light generators by (containing directory, name). A routine's light ramp stages
    /// name one.
    pub point_lights: HashMap<([u8; 4], [u8; 4]), ffxi_dat::generator::PointLightDef>,
    /// Generators whose setup links a Sep instead of a mesh (the Home Point's `snd0` ambient
    /// loop).
    pub sound_defs: HashMap<[u8; 4], ffxi_dat::particle_gen::SoundGeneratorDef>,
    /// Generators whose setup links a Distortion (0x22) — a screen-space haze/smear element.
    pub distortion_defs: HashMap<[u8; 4], ffxi_dat::particle_gen::DistortionGeneratorDef>,
    /// The same defs keyed by (containing directory, name). A stage resolves its generator in its
    /// own directory first, so `enm6/g002` (Aquaveil's haze) wins over a particle `g002` of another
    /// directory or tier.
    pub distortion_defs_by_dir:
        HashMap<([u8; 4], [u8; 4]), ffxi_dat::particle_gen::DistortionGeneratorDef>,
    /// Generators of kind 0x23, 0x2C, 0x5A or 0x5C. A Particle stage that names one draws
    /// nothing; [`ffxi_dat::particle_gen::ElementClass::outcome`] gives the reason.
    pub element_defs: HashMap<[u8; 4], ffxi_dat::particle_gen::ElementGeneratorDef>,
    // The same defs keyed by (containing directory, name). ROM/0/0.DAT defines four different
    // generators called `g010`, one per effect directory; the flat map keeps only the last.
    pub particle_defs_by_dir:
        HashMap<([u8; 4], [u8; 4]), ffxi_dat::particle_gen::ParticleGeneratorDef>,
    /// The directory each entry of the flat `particle_defs` map came from, so a def that only
    /// resolves through that last-writer-wins tier still knows the scope its own linked mesh,
    /// sprite sheet and texture resolve in.
    pub particle_def_dirs: HashMap<[u8; 4], [u8; 4]>,
    pub weighted_meshes:
        HashMap<([u8; 4], [u8; 4]), std::sync::Arc<ffxi_dat::weighted_mesh::WeightedMesh>>,
    /// The same meshes by name alone, for a generator whose own directory holds none. The last
    /// copy wins, as in the flat texture links.
    pub weighted_meshes_by_name:
        HashMap<[u8; 4], std::sync::Arc<ffxi_dat::weighted_mesh::WeightedMesh>>,
    pub point_lists: HashMap<([u8; 4], [u8; 4]), std::sync::Arc<ffxi_dat::vehicle::Spline>>,
    /// The raw points of each point list, which sec2 0x4E / 0x4F index by number. A list of
    /// one point makes no spline, so `point_lists` does not hold it.
    pub point_sets: HashMap<([u8; 4], [u8; 4]), std::sync::Arc<[[f32; 3]]>>,
    /// The same lists by name alone, the first copy in file order, for a def whose own
    /// directory holds none.
    pub point_sets_by_name: HashMap<[u8; 4], std::sync::Arc<[[f32; 3]]>>,
    pub keyframes: HashMap<[u8; 4], ffxi_dat::particle_gen::KeyFrameTrack>,
    /// The same tracks keyed by (containing directory, name). Each key keeps the FIRST copy in
    /// file order: FFXiMain.dll links a generator's track name by scanning the generator's own
    /// directory in file order and taking the first chunk of that kind and name. ROM/0/0.DAT
    /// repeats nine names with different curves across effect directories, and `hit8` holds
    /// two different `k083` tracks; the flat map above keeps only the last. The key holds the
    /// directory name, not the node: ROM/0/0.DAT has seven directories named `hit2`, but no two
    /// of them share a track name.
    pub keyframes_by_dir: HashMap<([u8; 4], [u8; 4]), ffxi_dat::particle_gen::KeyFrameTrack>,
    /// What a command takes when its name field is [`NO_NAME`].
    pub unnamed: UnnamedResources,
    /// The Sph rail chunk names (kind 0x4A) — a sound generator's sec2 0x6B path reference
    /// resolves against these. Only the names are kept: the zone sounds read the bodies
    /// (`zone_sfx`), and no other installed file has such a sound.
    pub sph_names: HashSet<[u8; 4]>,
    /// The weapon traces in file order. A trace stage takes the first one of its name
    /// ([`Self::weapon_trace`]), and a file can hold several.
    pub weapon_traces: Vec<([u8; 4], Arc<ffxi_dat::weapon_trace::WeaponTrace>)>,
    /// The routines of the directory tree this set was read from, for stage 0x73's
    /// nearest-first lookup. Empty for sets whose routines resolve by name alone.
    pub routine_tree: RoutineTree,
}

/// When the client reads the resource file an asset set came from. This decides the scale of
/// its D3m vertex colours.
///
/// FFXiMain.dll (reference-november) doubles D3m vertex colour bytes in place, clamped at
/// 0xFF, only while its zone loader reads the zone DAT. Guest-memory readbacks agree: Al
/// Zahbi's zone meshes authored at `40404040` are resident as `80808080`. The ROM/0/0.DAT
/// meshes and Wasp Sting's effect DAT 0x81EA meshes keep their authored bytes.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectFileLoad {
    /// Part of the zone load: the zone DAT and the weather and sky meshes it carries. Its
    /// meshes keep the doubled form that [`ffxi_dat::d3m::D3m::parse`] produces.
    ZoneLoad,
    /// Read at any other time: the global effect files at startup, and the per-action effect
    /// DATs and actor model DATs on demand. Its meshes get the raw D3DCOLOR scale.
    OutsideZoneLoad,
}

#[cfg(not(target_arch = "wasm32"))]
impl ActionAssets {
    /// Gives every mesh the vertex colour scale of a file read in the `load` context. Call it
    /// once, on the assets of one freshly parsed file, before it merges into another tier.
    pub fn apply_d3m_load_context(&mut self, load: EffectFileLoad) {
        if load == EffectFileLoad::ZoneLoad {
            self.texture_links.zone_load = true;
            return;
        }
        for d3m in self.d3ms.values_mut().chain(self.d3ms_by_dir.values_mut()) {
            d3m.keep_raw_vertex_colors();
        }
    }

    /// Fold `lower`'s entries in for keys this set does not already own (first tier wins), so an
    /// overlay's copy shadows the base while names only the lower tier ships survive. Schedulers
    /// and skeleton animations are deliberately not merged: they are per-file timelines, and the
    /// global dir's spell lookup needs only the mesh/texture/keyframe maps.
    pub fn extend_missing_from(&mut self, lower: &ActionAssets) {
        macro_rules! merge_map {
            ($field:ident) => {
                for (k, v) in &lower.$field {
                    if !self.$field.contains_key(k) {
                        self.$field.insert(k.clone(), v.clone());
                    }
                }
            };
        }
        merge_map!(generators);
        merge_map!(d3ms);
        merge_map!(d3ms_by_dir);
        merge_map!(mmbs);
        merge_map!(sprite_sheets);
        merge_map!(sprite_sheets_by_dir);
        merge_map!(seps);
        merge_map!(images);
        merge_map!(images_by_name);
        merge_map!(images_by_qualified_name);
        merge_map!(emitters);
        merge_map!(particle_defs);
        merge_map!(point_lights);
        merge_map!(sound_defs);
        merge_map!(distortion_defs);
        merge_map!(distortion_defs_by_dir);
        merge_map!(element_defs);
        merge_map!(particle_defs_by_dir);
        merge_map!(particle_def_dirs);
        merge_map!(weighted_meshes);
        merge_map!(weighted_meshes_by_name);
        merge_map!(point_lists);
        merge_map!(point_sets);
        merge_map!(point_sets_by_name);
        merge_map!(keyframes);
        merge_map!(keyframes_by_dir);
        self.unnamed.extend_missing_from(&lower.unnamed);
        self.sph_names.extend(lower.sph_names.iter().copied());
        self.weapon_traces
            .extend(lower.weapon_traces.iter().cloned());
        for (k, v) in &lower.texture_links.by_dir {
            self.texture_links
                .by_dir
                .entry(*k)
                .or_insert_with(|| v.clone());
        }
        for (k, v) in &lower.texture_links.flat {
            self.texture_links
                .flat
                .entry(*k)
                .or_insert_with(|| v.clone());
        }
        self.texture_links
            .effect_folder
            .extend(lower.texture_links.effect_folder.iter().cloned());
    }
}

impl ActionAssets {
    // research/xim EffectRoutineInstance.kt appendChildSequences — `resource.localDir` first, wider scopes
    // after. `local_dir` is the directory of the routine the stage was authored in, carried on
    // the stage because flattening merges routines from several directories into one timeline.
    pub fn particle_def(
        &self,
        local_dir: [u8; 4],
        id: &[u8; 4],
    ) -> Option<&ffxi_dat::particle_gen::ParticleGeneratorDef> {
        self.particle_def_scoped(local_dir, id).map(|(_, d)| d)
    }

    // research/xim ParticleInitializers.kt apply — a generator's linked mesh resolves against
    // `particle.creator.localDir`, the directory the GENERATOR was authored in, which is the
    // caller's routine dir only when the def resolved through the dir-scoped tier.
    pub fn particle_def_scoped(
        &self,
        local_dir: [u8; 4],
        id: &[u8; 4],
    ) -> Option<([u8; 4], &ffxi_dat::particle_gen::ParticleGeneratorDef)> {
        if let Some(def) = self.particle_defs_by_dir.get(&(local_dir, *id)) {
            return Some((local_dir, def));
        }
        let def = self.particle_defs.get(id)?;
        let dir = self
            .particle_def_dirs
            .get(id)
            .copied()
            .unwrap_or(ffxi_dat::scheduler::NO_LOCAL_DIR);
        Some((dir, def))
    }

    /// The distortion def a stage authored in `local_dir` names, when that directory holds one
    /// and no particle def of the same name.
    pub fn scoped_distortion_def(
        &self,
        local_dir: [u8; 4],
        id: &[u8; 4],
    ) -> Option<&ffxi_dat::particle_gen::DistortionGeneratorDef> {
        if self.particle_defs_by_dir.contains_key(&(local_dir, *id)) {
            return None;
        }
        self.distortion_defs_by_dir.get(&(local_dir, *id))
    }

    /// The keyframe track a generator authored in `local_dir` binds for `id`: its own
    /// directory's first copy, then the file-wide tier.
    ///
    /// FFXiMain.dll resolves the name once, while it links the generator, by scanning the
    /// generator's directory in file order and then each enclosing directory. The file-wide
    /// fallback here keeps the last copy instead of the first copy of the nearest enclosing
    /// directory. Every ROM/0/0.DAT generator that names a repeated track has its own copy.
    /// [`NO_NAME`] takes the first track of the search, whatever its name is.
    pub fn keyframe(
        &self,
        local_dir: [u8; 4],
        id: &[u8; 4],
    ) -> Option<&ffxi_dat::particle_gen::KeyFrameTrack> {
        if *id == NO_NAME {
            return self.unnamed.keyframes.get(local_dir);
        }
        self.keyframes_by_dir
            .get(&(local_dir, *id))
            .or_else(|| self.keyframes.get(id))
    }

    // research/xim ParticleLinkedDataProviders.kt getParticleMesh resolveStaticMeshLink — the effect
    // directory first, wider scopes after.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn d3m(&self, local_dir: [u8; 4], id: &[u8; 4]) -> Option<&ffxi_dat::d3m::D3m> {
        self.d3ms_by_dir
            .get(&(local_dir, *id))
            .or_else(|| self.d3ms.get(id))
    }

    // research/xim ParticleLinkedDataProviders.kt resolveStaticMeshLink resolveSpriteSheetLink — same order.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn sprite_sheet(
        &self,
        local_dir: [u8; 4],
        id: &[u8; 4],
    ) -> Option<&ffxi_dat::sprite_sheet::ParticleSpriteSheet> {
        self.sprite_sheets_by_dir
            .get(&(local_dir, *id))
            .or_else(|| self.sprite_sheets.get(id))
    }

    /// The weighted mesh a generator authored in `local_dir` links as `id`: the one in its own
    /// directory, else the one with that name anywhere in the DAT. In game 30261102_0 every
    /// generator that needs the second step finds one mesh, which is also the nearest one
    /// (docs/weighted-mesh-link-scope-implement-084c-w803-20261227.json).
    pub fn weighted_mesh(
        &self,
        local_dir: [u8; 4],
        id: &[u8; 4],
    ) -> Option<&ffxi_dat::weighted_mesh::WeightedMesh> {
        self.weighted_meshes
            .get(&(local_dir, *id))
            .or_else(|| self.weighted_meshes_by_name.get(id))
            .map(Arc::as_ref)
    }

    /// The trace a weapon trace stage names: the first in file order whose first three
    /// characters match, because the fourth character of the stage is a wildcard.
    pub fn weapon_trace(&self, id: &[u8; 4]) -> Option<&Arc<ffxi_dat::weapon_trace::WeaponTrace>> {
        self.weapon_traces
            .iter()
            .find(|(name, _)| name[..3] == id[..3])
            .map(|(_, trace)| trace)
    }
}

// A generator and the mesh/sheet/texture it references always ship in the same DAT, so a stage
// resolves against whichever single ActionAssets actually holds it, in retail's search order
// (research/xim EffectRoutineInstance.kt appendChildSequences): the routine DAT's own assets on
// the tracked entity, then the actor model's, then the global effect dir's. The Home Point's
// `bind` routine is an actor-tier case: its `tub0` is also a global-dir name, so skipping the
// actor tier drew ROM/0/0's hit spark in place of the crystal's `tubu` card.
pub fn assets_holding<'a>(
    local: Option<&'a ActionAssets>,
    actor: Option<&'a ActionAssets>,
    global: Option<&'a ActionAssets>,
    has: impl Fn(&ActionAssets) -> bool,
) -> Option<&'a ActionAssets> {
    [local, actor, global]
        .into_iter()
        .flatten()
        .find(|a| has(a))
}

/// One enclosing directory of a visited chunk: its name and raw header word.
#[derive(Debug, Clone, Copy)]
struct ResourceAncestor {
    name: [u8; 4],
    packed_header: u32,
}

// A routine and the generators it names share a chunk directory, and those names are only unique
// within it, so the walk carries the enclosing directory alongside each chunk. The visitor also
// receives every enclosing directory, innermost last.
fn walk_with_dirs(
    node: &ffxi_dat::chunk::ChunkNode<'_>,
    visit: &mut dyn FnMut([u8; 4], &[ResourceAncestor], &ffxi_dat::chunk::Chunk<'_>),
) {
    fn rec<'a>(
        node: &ffxi_dat::chunk::ChunkNode<'a>,
        dir: [u8; 4],
        ancestry: &mut Vec<ResourceAncestor>,
        visit: &mut dyn FnMut([u8; 4], &[ResourceAncestor], &ffxi_dat::chunk::Chunk<'a>),
    ) {
        let is_dir = node.chunk.kind == ChunkKind::Rmp as u8;
        let dir = if is_dir {
            ancestry.push(ResourceAncestor {
                name: node.chunk.name,
                packed_header: node.chunk.packed_header,
            });
            node.chunk.name
        } else {
            visit(dir, ancestry, &node.chunk);
            dir
        };
        for child in &node.children {
            rec(child, dir, ancestry, visit);
        }
        if is_dir {
            ancestry.pop();
        }
    }
    rec(
        node,
        ffxi_dat::scheduler::NO_LOCAL_DIR,
        &mut Vec::new(),
        visit,
    );
}

/// One point list chunk and the directory path it was read from.
struct ScopedPointList {
    path: Vec<[u8; 4]>,
    name: [u8; 4],
    points: Arc<[[f32; 3]]>,
    spline: Option<Arc<ffxi_dat::vehicle::Spline>>,
}

// FFXiMain.dll (reference-november) 0x100722c0 links a generator's point list (0x3E) by name:
// its own directory and subdirectories in file order, then each enclosing directory's subtree.
// Opcodes 0x4E, 0x4F (0x10048418) and 0x54 (0x1004842b) all take that search.
fn nearest_point_list<'a>(
    lists: &'a [ScopedPointList],
    generator_path: &[[u8; 4]],
    name: [u8; 4],
) -> Option<&'a ScopedPointList> {
    (0..=generator_path.len()).rev().find_map(|depth| {
        lists
            .iter()
            .find(|list| list.name == name && list.path.starts_with(&generator_path[..depth]))
    })
}

// The list may sit later in the file than the generator, so linking follows the walk. A list the
// generator's own directory already holds keeps its entry.
fn link_point_lists(
    assets: &mut ActionAssets,
    lists: &[ScopedPointList],
    references: &[(Vec<[u8; 4]>, [u8; 4])],
) {
    for (generator_path, name) in references {
        let Some(list) = nearest_point_list(lists, generator_path, *name) else {
            continue;
        };
        let dir = generator_path
            .last()
            .copied()
            .unwrap_or(ffxi_dat::scheduler::NO_LOCAL_DIR);
        assets
            .point_sets
            .entry((dir, *name))
            .or_insert_with(|| list.points.clone());
        if let Some(spline) = &list.spline {
            assets
                .point_lists
                .entry((dir, *name))
                .or_insert_with(|| spline.clone());
        }
    }
}

// docs/item-use-particle-lifetime-observations.json density_ancestry_contract: the generator and
// each enclosing directory up to the loaded root are checked. A `weat` name or header bit 31 on
// any of them sets the density bits. A generator outside any directory has no checked root.
const DENSITY_HEADER_BIT: u32 = 0x8000_0000;
const DENSITY_ANCESTOR_NAME: [u8; 4] = *b"weat";

fn particle_resource_scope(
    ancestry: &[ResourceAncestor],
    generator: &ffxi_dat::chunk::Chunk<'_>,
) -> ffxi_dat::particle_gen::ParticleResourceScope {
    use ffxi_dat::particle_gen::ParticleResourceScope;
    if ancestry.is_empty() {
        return ParticleResourceScope::Unknown;
    }
    let density = |name: [u8; 4], header: u32| {
        name == DENSITY_ANCESTOR_NAME || header & DENSITY_HEADER_BIT != 0
    };
    if density(generator.name, generator.packed_header)
        || ancestry.iter().any(|a| density(a.name, a.packed_header))
    {
        ParticleResourceScope::Environment
    } else {
        ParticleResourceScope::Ordinary
    }
}

/// The kind 0x06 camera routes of one action DAT, keyed by four-char name; a scheduler's
/// CameraRoute stage names one of these (research/XIClient Game/Scheduler/Tags/0x04.cpp).
pub type ActionDatCameras = HashMap<[u8; 4], ffxi_dat::camera::CameraResource>;

pub fn parse_action_bytes(bytes: &[u8]) -> (Vec<Scheduler>, ActionAssets, ActionDatCameras) {
    let (schedulers, assets, _report, cameras) = parse_action_bytes_reporting(bytes);
    (schedulers, assets, cameras)
}

pub fn parse_action_bytes_reporting(
    bytes: &[u8],
) -> (
    Vec<Scheduler>,
    ActionAssets,
    EffectCoverageReport,
    ActionDatCameras,
) {
    parse_action_tree_reporting(&ffxi_dat::chunk::walk_tree(bytes))
}

/// The raw payload of one generator block no section arm decoded — what an unknown opcode
/// actually carried. `args_sample` is capped so a corpus-wide walk stays bounded; the full
/// length is `size_words * 4 - 4`.
pub const DROPPED_ARGS_SAMPLE_BYTES: usize = 32;

#[derive(Debug, Clone)]
pub struct DroppedOpcodeDetail {
    pub name: [u8; 4],
    pub dir: [u8; 4],
    pub section: ffxi_dat::particle_gen::GeneratorSection,
    pub opcode: u8,
    /// The block's size in 4-byte words, header word included.
    pub size_words: usize,
    /// The payload after the header word, capped at DROPPED_ARGS_SAMPLE_BYTES.
    pub args_sample: Vec<u8>,
}

/// What one effect-DAT parse understood nothing of: scheduler stages whose opcode reaches no
/// `StageKind` arm, and generator blocks no section arm decoded. Both are silent degradations —
/// the routine still runs, missing whatever the instruction said — so they are counted rather
/// than dropped.
#[derive(Default, Debug, Clone)]
pub struct EffectCoverageReport {
    /// (routine name, raw opcode, stage length in dwords)
    pub unknown_stages: Vec<([u8; 4], u8, u8)>,
    /// (generator chunk name, section, opcode, outcome) for every generator block walked.
    pub generator_opcodes: Vec<(
        [u8; 4],
        ffxi_dat::particle_gen::GeneratorSection,
        u8,
        ffxi_dat::particle_gen::GeneratorOpcodeOutcome,
    )>,
    /// The raw payload of every Dropped block, for the unknown-opcode table.
    pub dropped_opcode_details: Vec<DroppedOpcodeDetail>,
    /// (generator name, raw kind byte, linked data id, directory) for chunks whose
    /// StandardParticleSetup names a kind the reader does not recognise — refused outright,
    /// nothing renders.
    pub unknown_linked_data_kinds: Vec<([u8; 4], u8, [u8; 4], [u8; 4])>,
}

impl EffectCoverageReport {
    pub fn dropped_generator_opcodes(
        &self,
    ) -> impl Iterator<Item = ([u8; 4], ffxi_dat::particle_gen::GeneratorSection, u8)> + '_ {
        self.generator_opcodes
            .iter()
            .filter(|(.., outcome)| {
                *outcome == ffxi_dat::particle_gen::GeneratorOpcodeOutcome::Dropped
            })
            .map(|&(name, section, opcode, _)| (name, section, opcode))
    }
}

// Chunk ids are only unique within a directory, and a zone DAT repeats them across weat/ subtrees
// (zone 123 carries `clod` and `hm01..hm15` under both weat/rain and weat/squl), so a consumer
// that owns one subtree must build its assets from that subtree alone or it binds the wrong
// mesh/texture/keyframe.
pub fn parse_action_tree(
    node: &ffxi_dat::chunk::ChunkNode<'_>,
) -> (Vec<Scheduler>, ActionAssets, ActionDatCameras) {
    let (schedulers, assets, _report, cameras) = parse_action_tree_reporting(node);
    (schedulers, assets, cameras)
}

pub fn parse_action_tree_reporting(
    node: &ffxi_dat::chunk::ChunkNode<'_>,
) -> (
    Vec<Scheduler>,
    ActionAssets,
    EffectCoverageReport,
    ActionDatCameras,
) {
    let mut schedulers = Vec::new();
    let mut assets = ActionAssets::default();
    let mut report = EffectCoverageReport::default();
    let mut cameras = ActionDatCameras::new();
    let mut point_lists = Vec::new();
    let mut point_references = Vec::new();
    walk_with_dirs(node, &mut |dir, ancestry, c| {
        let Some(kind) = ChunkKind::from_u8(c.kind) else {
            return;
        };
        match kind {
            ChunkKind::Scheduler => {
                if let Ok(s) = Scheduler::parse_in_dir(dir, c.name, c.data) {
                    report.unknown_stages.extend(
                        s.stages
                            .iter()
                            .map(|t| t.stage)
                            .filter(|st| {
                                st.kind == StageKind::Unknown
                                    && !ffxi_dat::scheduler::is_structural_opcode(st.raw_type)
                            })
                            .map(|st| (s.name, st.raw_type, st.stage_words)),
                    );
                    // Stage 0x73 resolves its routine name nearest-first through the directory
                    // path the scheduler was read from, so an entity's own tree must hold every
                    // scheduler with that path, not only the flat by-name list.
                    assets
                        .routine_tree
                        .push(ancestry.iter().map(|a| a.name).collect(), s.clone());
                    schedulers.push(s);
                }
            }
            ChunkKind::Generator => {
                let mut sink = |section, opcode, size_words, args: &[u8], outcome| {
                    report
                        .generator_opcodes
                        .push((c.name, section, opcode, outcome));
                    if outcome == ffxi_dat::particle_gen::GeneratorOpcodeOutcome::Dropped {
                        report.dropped_opcode_details.push(DroppedOpcodeDetail {
                            name: c.name,
                            dir,
                            section,
                            opcode,
                            size_words,
                            args_sample: args
                                .iter()
                                .take(DROPPED_ARGS_SAMPLE_BYTES)
                                .copied()
                                .collect(),
                        });
                    }
                };
                if let Ok(Some(g)) = Generator::parse(c.name, c.data) {
                    assets.generators.insert(c.name, g);
                }
                if let Ok(Some(e)) = Generator::parse_particle_emitter(c.data) {
                    assets.emitters.insert(c.name, e);
                }
                if let Ok(Some(light)) = Generator::parse_point_light(c.data) {
                    assets.point_lights.insert((dir, c.name), light);
                }
                match ffxi_dat::particle_gen::ParticleGeneratorDef::parse_detailed(
                    c.data, &mut sink,
                ) {
                    Ok(Some(mut d)) => {
                        d.resource_scope = particle_resource_scope(ancestry, c);
                        d.chunk_rank = assets.particle_defs_by_dir.len() as u32;
                        assets.particle_defs.insert(c.name, d);
                        assets.particle_def_dirs.insert(c.name, dir);
                        assets.particle_defs_by_dir.insert((dir, c.name), d);
                        let lists = [
                            d.point_list_position.map(|(_, list)| list),
                            d.point_spawn.map(|spawn| spawn.list),
                        ];
                        for list in lists.into_iter().flatten() {
                            let path: Vec<[u8; 4]> = ancestry.iter().map(|a| a.name).collect();
                            point_references.push((path, list));
                        }
                    }
                    Err(ffxi_dat::DatError::UnknownLinkedDataType {
                        name,
                        kind,
                        linked_id,
                    }) => {
                        // Hard error per the reader contract: refuse the chunk and say exactly
                        // what it was — no stand-in render, no silent drop.
                        report
                            .unknown_linked_data_kinds
                            .push((name, kind, linked_id, dir));
                        tracing::error!(
                            "generator {:?}: unknown linked_data_type {kind:#04x} (linked id {:?}) — chunk refused",
                            name, linked_id,
                        );
                    }
                    _ => {}
                }
                if let Ok(Some(d)) =
                    ffxi_dat::particle_gen::SoundGeneratorDef::parse_detailed(c.data, &mut sink)
                {
                    assets.sound_defs.insert(c.name, d);
                }
                if let Ok(Some(d)) = ffxi_dat::particle_gen::DistortionGeneratorDef::parse_detailed(
                    c.data, &mut sink,
                ) {
                    assets.distortion_defs.insert(c.name, d);
                    assets.distortion_defs_by_dir.insert((dir, c.name), d);
                }
                if let Ok(Some(d)) =
                    ffxi_dat::particle_gen::ElementGeneratorDef::parse_detailed(c.data, &mut sink)
                {
                    assets.element_defs.insert(c.name, d);
                }
            }
            ChunkKind::WeightedMesh => {
                if let Some(mesh) = ffxi_dat::weighted_mesh::WeightedMesh::parse(c.data) {
                    let mesh = Arc::new(mesh);
                    assets.weighted_meshes_by_name.insert(c.name, mesh.clone());
                    assets.weighted_meshes.entry((dir, c.name)).or_insert(mesh);
                }
            }
            ChunkKind::WeaponTrace => {
                if let Some(trace) = ffxi_dat::weapon_trace::WeaponTrace::parse(c.data) {
                    assets.weapon_traces.push((c.name, Arc::new(trace)));
                }
            }
            ChunkKind::PointList => {
                if let Some(list) = ffxi_dat::vehicle::PointList::parse(c.data) {
                    let points: Arc<[[f32; 3]]> = list.0.as_slice().into();
                    assets.unnamed.point_sets.note(dir, &points);
                    assets
                        .point_sets
                        .entry((dir, c.name))
                        .or_insert_with(|| points.clone());
                    assets
                        .point_sets_by_name
                        .entry(c.name)
                        .or_insert_with(|| points.clone());
                    let spline = ffxi_dat::vehicle::Spline::new(list.0).map(Arc::new);
                    if let Some(spline) = &spline {
                        assets
                            .point_lists
                            .entry((dir, c.name))
                            .or_insert_with(|| spline.clone());
                    }
                    point_lists.push(ScopedPointList {
                        path: ancestry.iter().map(|a| a.name).collect(),
                        name: c.name,
                        points,
                        spline,
                    });
                }
            }
            ChunkKind::KeyFrame => {
                let track = ffxi_dat::particle_gen::KeyFrameTrack::parse(c.data);
                assets.unnamed.keyframes.note(dir, &track);
                assets
                    .keyframes_by_dir
                    .entry((dir, c.name))
                    .or_insert_with(|| track.clone());
                assets.keyframes.insert(c.name, track);
            }
            #[cfg(not(target_arch = "wasm32"))]
            ChunkKind::D3m => {
                if let Ok(d) = ffxi_dat::d3m::D3m::parse(c.name, c.data) {
                    assets.d3ms_by_dir.insert((dir, c.name), d.clone());
                    assets.d3ms.insert(c.name, d);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            ChunkKind::Mmb => {
                if let Some(mesh) = mmb_sprite_mesh(c.data) {
                    assets.mmbs.insert(c.name, mesh);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            ChunkKind::SpriteSheet => {
                if let Some(ss) = ffxi_dat::sprite_sheet::ParticleSpriteSheet::parse(c.data) {
                    assets
                        .sprite_sheets_by_dir
                        .insert((dir, c.name), ss.clone());
                    assets.sprite_sheets.insert(c.name, ss);
                }
            }
            ChunkKind::Sep => {
                if let Ok(s) = Sep::parse(c.name, c.data) {
                    assets.seps.insert(c.name, s);
                }
            }
            // research/XIClient ResourceType.h `Sph = 74` — the rail a sound generator's sec2
            // 0x6B path reference resolves against. Only zone files use one, and the zone sounds
            // read its body themselves.
            ChunkKind::Path => {
                assets.sph_names.insert(c.name);
            }
            // research/XIClient include/World/Camera/CameraFormat.h - the camera route a
            // scheduler's 0x04 stage drives; keyed by name like every other chunk here.
            ChunkKind::Camera => {
                if let Ok(cam) = ffxi_dat::camera::CameraResource::parse(c.name, c.data) {
                    cameras.insert(c.name, cam);
                }
            }
            ChunkKind::AnimMo2 => {
                let id = ffxi_dat::datid::DatId::from_name(&c.name);
                assets
                    .animations
                    .push(ffxi_dat::skel_anim::parse(id, c.data));
            }
            #[cfg(not(target_arch = "wasm32"))]
            ChunkKind::Img => {
                if let Ok(tex) = ffxi_dat::texture::decode_texture(c.data) {
                    if let Some((category, id)) = ffxi_dat::texture::extract_texture_tokens(c.data)
                    {
                        assets
                            .images_by_qualified_name
                            .insert((category, id.clone()), tex.clone());
                        assets.images_by_name.insert(id, tex.clone());
                    }
                    assets.images.insert(c.name, tex);
                }
            }
            _ => {}
        }
    });
    link_point_lists(&mut assets, &point_lists, &point_references);
    #[cfg(not(target_arch = "wasm32"))]
    {
        assets.texture_links = TextureLinks::resolve(node);
    }
    (schedulers, assets, report, cameras)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn mmb_sprite_mesh(data: &[u8]) -> Option<MmbSpriteMesh> {
    let dec = ffxi_dat::mmb::decrypt(data).ok()?;
    let models = ffxi_dat::mmb::parse_models(&dec);
    let MergedMmbModels {
        positions,
        uvs,
        colors,
        normals,
        indices,
        texture_name,
        parts,
    } = merge_mmb_models(&models);
    if positions.is_empty() || indices.is_empty() {
        return None;
    }
    let bounds_half_extent = ffxi_dat::mmb::MmbHeader::parse(&dec)
        .ok()
        .and_then(|header| header.local_bounds())
        .map_or([0.0; 3], |(lo, hi)| {
            std::array::from_fn(|i| (hi[i] - lo[i]) / 2.0)
        });
    Some(MmbSpriteMesh {
        positions,
        uvs,
        colors,
        normals,
        indices,
        texture_name,
        parts,
        bounds_half_extent,
    })
}

#[cfg(not(target_arch = "wasm32"))]
struct MergedMmbModels {
    positions: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
    texture_name: String,
    parts: Vec<MmbMeshPart>,
}

// The models of one MMB in one vertex and index list. The reference draws each model with the
// texture that the model itself names
// (docs/zeruhn-water-wheel-observations-implement-084c-w41-20261224.json), so `parts` keeps the
// index run of each.
#[cfg(not(target_arch = "wasm32"))]
fn merge_mmb_models(models: &[ffxi_dat::mmb::MmbModel]) -> MergedMmbModels {
    let mut positions = Vec::new();
    let mut uvs = Vec::new();
    let mut colors = Vec::new();
    let mut normals = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut parts: Vec<MmbMeshPart> = Vec::new();
    let mut texture_name = String::new();
    for m in models {
        if m.vertices.is_empty() || m.indices.is_empty() {
            continue;
        }
        if texture_name.is_empty() && !m.texture_name.is_empty() {
            texture_name = m.texture_name.clone();
        }
        let base = positions.len() as u32;
        let first_index = indices.len();
        let vert_count = m.vertices.len() as u16;
        for v in &m.vertices {
            positions.push(v.pos);
            uvs.push(v.uv);
            normals.push(v.normal);
            colors.push(
                v.rgba
                    .map(|c| c as f32 / ffxi_dat::mmb::VERTEX_COLOR_DIVISOR),
            );
        }
        for tri in m.indices.as_chunks::<3>().0 {
            if tri.iter().all(|&i| i < vert_count) {
                indices.extend(tri.iter().map(|&i| base + i as u32));
            }
        }
        let index_count = indices.len() - first_index;
        if index_count == 0 {
            continue;
        }
        match parts.last_mut() {
            Some(last) if last.texture_name == m.texture_name => last.index_count += index_count,
            _ => parts.push(MmbMeshPart {
                texture_name: m.texture_name.clone(),
                index_count,
            }),
        }
    }
    MergedMmbModels {
        positions,
        uvs,
        colors,
        normals,
        indices,
        texture_name,
        parts,
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// The effects resource of an actor DAT. `ffxi_actor_render` attaches it at actor spawn, and
/// `spawn_actor_auto_run_particles` starts its auto-run generators.
#[derive(Component)]
pub struct ActorAutoRunEffects {
    pub assets: std::sync::Arc<ActionAssets>,
}

#[cfg(not(target_arch = "wasm32"))]
/// Marks an actor whose model load and gate resume start no auto-run generator. Its routines
/// still start them. Insert it with [`ActorAutoRunEffects`].
#[derive(Component)]
pub struct NoModelLoadStarts;

#[cfg(test)]
mod tests {
    use super::*;

    fn mmb_model(texture_name: &str, triangles: usize) -> ffxi_dat::mmb::MmbModel {
        let vertex = ffxi_dat::mmb::MmbVertex {
            pos: [0.0; 3],
            delta: [0.0; 3],
            normal: [0.0, 1.0, 0.0],
            rgba: [128; 4],
            uv: [0.0; 2],
        };
        ffxi_dat::mmb::MmbModel {
            texture_name: texture_name.to_string(),
            blending: 0,
            render_state: ffxi_dat::mmb::MmbRenderState::from_blending(0),
            vertex_blend_enabled: false,
            vertices: vec![vertex; 3],
            indices: [0, 1, 2].repeat(triangles),
            camera_indices: None,
        }
    }

    fn part(texture_name: &str, index_count: usize) -> MmbMeshPart {
        MmbMeshPart {
            texture_name: texture_name.to_string(),
            index_count,
        }
    }

    #[test]
    fn merged_mmb_models_keep_each_texture_name_and_index_run_in_order() {
        let merged = merge_mmb_models(&[mmb_model("kassya1", 2), mmb_model("suisya1", 3)]);
        assert_eq!(merged.parts, [part("kassya1", 6), part("suisya1", 9)]);
        assert_eq!(merged.indices[..6], [0, 1, 2, 0, 1, 2]);
        assert_eq!(merged.indices[6..9], [3, 4, 5]);
        assert_eq!(merged.texture_name, "kassya1");
    }

    #[test]
    fn merged_mmb_models_with_one_texture_form_one_part() {
        let merged = merge_mmb_models(&[mmb_model("suisya1", 1), mmb_model("suisya1", 2)]);
        assert_eq!(merged.parts, [part("suisya1", 9)]);
        assert_eq!(merged.indices.len(), 9);
        assert_eq!(merged.texture_name, "suisya1");
    }

    #[test]
    fn a_trace_stage_takes_the_first_trace_of_its_name() {
        use ffxi_dat::weapon_trace::WeaponTrace;
        let set = |traces: &[(&[u8; 4], u8)]| ActionAssets {
            weapon_traces: traces
                .iter()
                .map(|(name, start)| {
                    let trace = WeaponTrace::new(30, *start, 45, Vec::new());
                    (**name, Arc::new(trace))
                })
                .collect(),
            ..Default::default()
        };
        let start =
            |assets: &ActionAssets, id| assets.weapon_trace(id).map(|trace| trace.sample_frame(0));
        let mut assets = set(&[(b"b1a0", 1), (b"b0a0", 2), (b"b0a1", 3)]);
        assert_eq!(start(&assets, b"b0a?"), Some(2.0));
        assert_eq!(start(&assets, b"b2a?"), None);
        assets.extend_missing_from(&set(&[(b"b0a0", 4), (b"b2a0", 5)]));
        assert_eq!(start(&assets, b"b0a?"), Some(2.0));
        assert_eq!(start(&assets, b"b2a?"), Some(5.0));
    }

    #[test]
    fn a_point_list_links_from_the_nearest_enclosing_directory() {
        let list = |path: &[&[u8; 4]], x: f32| ScopedPointList {
            path: path.iter().map(|d| **d).collect(),
            name: *b"saka",
            points: vec![[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0]].into(),
            spline: ffxi_dat::vehicle::Spline::new(vec![[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0]])
                .map(Arc::new),
        };
        let lists = [
            list(&[b"d_ri", b"mode"], 1.0),
            list(&[b"d_ri", b"effe"], 2.0),
        ];
        let generator = [*b"d_ri", *b"effe", *b"saka"];
        let found = nearest_point_list(&lists, &generator, *b"saka").unwrap();
        assert_eq!(found.points[0], [2.0, 0.0, 0.0]);
        assert!(nearest_point_list(&lists, &generator, *b"none").is_none());

        let mut assets = ActionAssets::default();
        link_point_lists(&mut assets, &lists, &[(generator.to_vec(), *b"saka")]);
        assert!(assets.point_lists.contains_key(&(*b"saka", *b"saka")));
        assert_eq!(assets.point_sets[&(*b"saka", *b"saka")][0], [2.0, 0.0, 0.0]);
    }

    // docs/item-use-particle-lifetime-observations.json density_ancestry_contract.
    #[test]
    fn particle_resource_scope_checks_the_generator_and_every_directory() {
        use ffxi_dat::particle_gen::ParticleResourceScope;
        const DIRECTORY_HEADER: u32 = 0x101;
        let generator = |name: [u8; 4], packed_header: u32| ffxi_dat::chunk::Chunk {
            name,
            kind: ChunkKind::Generator as u8,
            data: &[],
            offset: 0,
            packed_header,
        };
        let dir = |name: [u8; 4], packed_header: u32| ResourceAncestor {
            name,
            packed_header,
        };
        let kir3 = generator(*b"kir3", 0);
        let root = dir(*b"up_i", DIRECTORY_HEADER);
        assert_eq!(
            particle_resource_scope(&[root], &kir3),
            ParticleResourceScope::Ordinary
        );
        assert_eq!(
            particle_resource_scope(&[], &kir3),
            ParticleResourceScope::Unknown,
            "a generator outside any directory has no checked root"
        );
        assert_eq!(
            particle_resource_scope(&[dir(*b"weat", DIRECTORY_HEADER), root], &kir3),
            ParticleResourceScope::Environment
        );
        assert_eq!(
            particle_resource_scope(&[root, dir(*b"sub0", DENSITY_HEADER_BIT)], &kir3),
            ParticleResourceScope::Environment
        );
        assert_eq!(
            particle_resource_scope(&[root], &generator(*b"kir3", DENSITY_HEADER_BIT)),
            ParticleResourceScope::Environment
        );
    }
}
