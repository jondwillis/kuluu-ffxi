//! Name lookup of a particle generator's linked resource over the folder tree of its DAT.
//!
//! Observed reference rule (docs/particle-mesh-lookup-order-observations-20261129.json, pin
//! 4cb22de1, FFXiMain.dll d809ebe3) for a generator authored in a zone DAT:
//!
//! 1. Search the subtree of the generator's enclosing folder, nested folders included, in DAT
//!    file order. The first chunk of the linked type with the linked name wins.
//! 2. If none, search the subtree of each further enclosing folder in turn, up to the DAT's top
//!    folder. Each of these scopes includes the sibling subtrees of the previous one.
//! 3. If none, search DAT 0's top folder `syst` the same way. Other top folders are not searched.
//! 4. Only the linked type matches. A nearer chunk with the same name and another type neither
//!    wins nor stops the search.
//! 5. For a D3m (0x1F) link only: if all of that fails, search MMB (0x2E) chunks in the same
//!    order. The found MMB supplies only its 16-byte model name. The link binds the first zone
//!    MMB with that model name in DAT file order and draws on the MMB path.
//!
//! The same-scope tie-break (first in file order) comes from a static reading only. The record
//! says that sprite-sheet (0x21) and weighted-mesh (0x25) links use the same search without
//! step 5, also from a static reading.
//!
//! [`DatResourceTree`] indexes one DAT for these scoped searches, and [`ResourceScopes`] applies
//! the rule. [`link_zone_mesh`] decodes what a zone or weather generator binds, for D3m,
//! sprite-sheet and weighted-mesh links. Action generators keep their name-keyed lookups.
//! All of this runs when a generator set is built, never per frame.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::OnceLock;

use ffxi_dat::d3m::D3m;
use ffxi_dat::mmb::MODEL_NAME_LEN;
use ffxi_dat::particle_gen::{ParticleGeneratorDef, ParticleMeshKind};
use ffxi_dat::sprite_sheet::ParticleSpriteSheet;
use ffxi_dat::texture::DecodedTexture;
use ffxi_dat::ChunkKind;

use crate::action_assets::{mmb_sprite_mesh, ActionAssets, MmbSpriteMesh};

/// The DAT 0 top folder that step 3 searches.
pub const GLOBAL_TOP_FOLDER: [u8; 4] = *b"syst";

/// A chunk of a [`DatResourceTree`], by its position in DAT file order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ResourceNodeId(u32);

#[derive(Debug)]
struct ResourceNode {
    name: [u8; 4],
    kind: u8,
    /// The enclosing folder. `None` for a top-level chunk, such as the DAT's top folder.
    parent: Option<u32>,
    /// One past the last node of this node's subtree, so a leaf ends at its own index + 1.
    end: u32,
    offset: usize,
    body: Range<usize>,
}

/// The Img chunks of a tree, by the names a mesh, sheet or MMB uses to name its texture.
#[derive(Default)]
struct TextureIndex {
    by_qualified_name: HashMap<(String, String), Vec<u32>>,
    by_name: HashMap<String, Vec<u32>>,
}

/// Every Img of a tree by the raw bytes the reference resolver compares, in file order.
#[derive(Default)]
struct RawNameIndex {
    by_name: HashMap<[u8; 16], Vec<u32>>,
    by_local_half: HashMap<[u8; 8], Vec<u32>>,
}

/// One DAT's chunks in file order, indexed so that a name search in one folder subtree costs
/// a binary search.
///
/// File order is a pre-order walk, so each folder's subtree is one contiguous range of
/// nodes. The end-of-folder markers are not nodes.
pub struct DatResourceTree {
    bytes: Vec<u8>,
    nodes: Vec<ResourceNode>,
    by_kind_name: HashMap<(u8, [u8; 4]), Vec<u32>>,
    by_offset: HashMap<usize, u32>,
    /// Built on the first texture search outside an asset tier.
    textures: OnceLock<TextureIndex>,
    /// Built on the first mesh texture link.
    raw_names: OnceLock<RawNameIndex>,
    /// The first MMB of each model name, built on the first MMB fallback.
    mmb_models: OnceLock<HashMap<[u8; MODEL_NAME_LEN], u32>>,
}

/// A texture name as one of the three keys the asset tiers also use.
#[derive(Clone, Copy, Debug)]
pub enum TextureKey<'k> {
    /// The full (namespace, local) pair of an Img header name.
    Qualified(&'k str, &'k str),
    /// The local half alone.
    Name(&'k str),
    /// The four-character Img chunk name.
    ChunkName([u8; 4]),
}

fn first_in(ids: &[u32], range: Range<u32>) -> Option<u32> {
    let at = ids.partition_point(|&id| id < range.start);
    ids.get(at).copied().filter(|&id| id < range.end)
}

impl DatResourceTree {
    pub fn new(bytes: Vec<u8>) -> Self {
        let mut nodes: Vec<ResourceNode> = Vec::new();
        let mut open: Vec<u32> = Vec::new();
        for chunk in ffxi_dat::chunk::walk(&bytes).map_while(Result::ok) {
            if chunk.kind == 0 {
                if let Some(folder) = open.pop() {
                    nodes[folder as usize].end = nodes.len() as u32;
                }
                continue;
            }
            let id = nodes.len() as u32;
            let body_start = chunk.offset + 16;
            nodes.push(ResourceNode {
                name: chunk.name,
                kind: chunk.kind,
                parent: open.last().copied(),
                end: id + 1,
                offset: chunk.offset,
                body: body_start..body_start + chunk.data.len(),
            });
            if chunk.kind == ChunkKind::Rmp as u8 {
                open.push(id);
            }
        }
        // A truncated DAT leaves folders without an end marker; they run to the last chunk.
        for folder in open {
            nodes[folder as usize].end = nodes.len() as u32;
        }
        let mut by_kind_name: HashMap<(u8, [u8; 4]), Vec<u32>> = HashMap::new();
        let mut by_offset = HashMap::with_capacity(nodes.len());
        for (id, node) in nodes.iter().enumerate() {
            by_kind_name
                .entry((node.kind, node.name))
                .or_default()
                .push(id as u32);
            by_offset.insert(node.offset, id as u32);
        }
        Self {
            bytes,
            nodes,
            by_kind_name,
            by_offset,
            textures: OnceLock::new(),
            raw_names: OnceLock::new(),
            mmb_models: OnceLock::new(),
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The chunk whose header starts at byte `offset` of the DAT.
    pub fn node_at_offset(&self, offset: usize) -> Option<ResourceNodeId> {
        self.by_offset.get(&offset).copied().map(ResourceNodeId)
    }

    /// The top-level folder called `name`.
    pub fn top_folder(&self, name: [u8; 4]) -> Option<ResourceNodeId> {
        self.by_kind_name
            .get(&(ChunkKind::Rmp as u8, name))?
            .iter()
            .copied()
            .find(|&id| self.node(id).parent.is_none())
            .map(ResourceNodeId)
    }

    fn node(&self, id: u32) -> &ResourceNode {
        &self.nodes[id as usize]
    }

    pub fn name(&self, id: ResourceNodeId) -> [u8; 4] {
        self.node(id.0).name
    }

    pub fn kind(&self, id: ResourceNodeId) -> u8 {
        self.node(id.0).kind
    }

    /// The chunk's byte offset in the DAT.
    pub fn offset(&self, id: ResourceNodeId) -> usize {
        self.node(id.0).offset
    }

    /// The chunk body, after its 16-byte header.
    pub fn data(&self, id: ResourceNodeId) -> &[u8] {
        &self.bytes[self.node(id.0).body.clone()]
    }

    /// The folder path of the chunk, such as `f_qu/effe/zcry/ligh`, for diagnostics.
    pub fn path(&self, id: ResourceNodeId) -> String {
        let mut names: Vec<String> = std::iter::successors(Some(id.0), |&n| self.node(n).parent)
            .map(|n| {
                String::from_utf8_lossy(&self.node(n).name)
                    .trim_end()
                    .to_string()
            })
            .collect();
        names.reverse();
        names.join("/")
    }

    fn subtree(&self, folder: u32) -> Range<u32> {
        folder + 1..self.node(folder).end
    }

    /// The node ranges of steps 1 and 2: the enclosing folder's subtree, then each further
    /// enclosing folder's subtree, nearest first. A chunk outside every folder searches the
    /// whole DAT.
    fn scopes(&self, from: ResourceNodeId) -> impl Iterator<Item = Range<u32>> + '_ {
        let enclosing = self.node(from.0).parent;
        let whole = enclosing.is_none().then_some(0..self.nodes.len() as u32);
        std::iter::successors(enclosing, |&folder| self.node(folder).parent)
            .map(|folder| self.subtree(folder))
            .chain(whole)
    }

    fn widen(&self, from: ResourceNodeId, ids: &[u32]) -> Option<ResourceNodeId> {
        self.scopes(from)
            .find_map(|range| first_in(ids, range))
            .map(ResourceNodeId)
    }

    /// Steps 1 and 2 for a chunk of `kind` called `name`.
    pub fn find_widening(
        &self,
        from: ResourceNodeId,
        kind: u8,
        name: [u8; 4],
    ) -> Option<ResourceNodeId> {
        self.widen(from, self.by_kind_name.get(&(kind, name))?)
    }

    /// The first chunk of `kind` called `name` in `folder`'s subtree, in file order.
    pub fn find_in_folder(
        &self,
        folder: ResourceNodeId,
        kind: u8,
        name: [u8; 4],
    ) -> Option<ResourceNodeId> {
        first_in(
            self.by_kind_name.get(&(kind, name))?,
            self.subtree(folder.0),
        )
        .map(ResourceNodeId)
    }

    fn texture_index(&self) -> &TextureIndex {
        self.textures.get_or_init(|| {
            let mut index = TextureIndex::default();
            for (id, node) in self.nodes.iter().enumerate() {
                if node.kind != ChunkKind::Img as u8 {
                    continue;
                }
                let body = &self.bytes[node.body.clone()];
                if let Some((namespace, local)) = ffxi_dat::texture::extract_texture_tokens(body) {
                    index
                        .by_name
                        .entry(local.clone())
                        .or_default()
                        .push(id as u32);
                    index
                        .by_qualified_name
                        .entry((namespace, local))
                        .or_default()
                        .push(id as u32);
                }
            }
            index
        })
    }

    /// The Img chunk that steps 1 and 2 reach from `from` for `key`.
    pub fn find_texture_widening(
        &self,
        from: ResourceNodeId,
        key: TextureKey<'_>,
    ) -> Option<ResourceNodeId> {
        let ids = match key {
            TextureKey::Qualified(namespace, local) => self
                .texture_index()
                .by_qualified_name
                .get(&(namespace.to_string(), local.to_string()))?,
            TextureKey::Name(local) => self.texture_index().by_name.get(local)?,
            TextureKey::ChunkName(name) => self.by_kind_name.get(&(ChunkKind::Img as u8, name))?,
        };
        self.widen(from, ids)
    }

    fn raw_name_index(&self) -> &RawNameIndex {
        self.raw_names.get_or_init(|| {
            let mut index = RawNameIndex::default();
            for (id, node) in self.nodes.iter().enumerate() {
                if node.kind != ChunkKind::Img as u8 {
                    continue;
                }
                if let Some(name) = ffxi_dat::texture::img_raw_name(&self.bytes[node.body.clone()])
                {
                    index.by_name.entry(name).or_default().push(id as u32);
                    index
                        .by_local_half
                        .entry(ffxi_dat::texture::local_half(&name))
                        .or_default()
                        .push(id as u32);
                }
            }
            index
        })
    }

    /// Tier 1 of the texture name resolver: the first Img, in file order, in the subtree of
    /// the folder that encloses `from` whose raw name equals `name`. A chunk outside every
    /// folder searches the whole DAT. The search never widens.
    pub fn find_texture_in_enclosing_folder(
        &self,
        from: ResourceNodeId,
        name: &[u8; 16],
    ) -> Option<ResourceNodeId> {
        let ids = self.raw_name_index().by_name.get(name)?;
        let range = match self.node(from.0).parent {
            Some(folder) => self.subtree(folder),
            None => 0..self.nodes.len() as u32,
        };
        first_in(ids, range)
            .filter(|_| name.iter().all(u8::is_ascii))
            .map(ResourceNodeId)
    }

    /// The first Img, in file order, whose local half equals `half`. `effect_folder_only`
    /// keeps Imgs that sit directly in a folder `effe` inside a top folder `syst`.
    pub fn find_texture_by_local_half(
        &self,
        half: &[u8; 8],
        effect_folder_only: bool,
    ) -> Option<ResourceNodeId> {
        let is_effect_child = |id: u32| {
            let folder = self.node(id).parent.map(|p| self.node(p));
            folder.is_some_and(|folder| {
                folder.name == *b"effe"
                    && folder
                        .parent
                        .is_some_and(|top| self.node(top).name == GLOBAL_TOP_FOLDER)
            })
        };
        self.raw_name_index()
            .by_local_half
            .get(half)?
            .iter()
            .copied()
            .find(|&id| !effect_folder_only || is_effect_child(id))
            .map(ResourceNodeId)
    }

    pub fn decode_texture(&self, id: ResourceNodeId) -> Option<DecodedTexture> {
        ffxi_dat::texture::decode_texture(self.data(id)).ok()
    }

    /// The 16-byte model name of an MMB chunk.
    pub fn mmb_model_name(&self, id: ResourceNodeId) -> Option<[u8; MODEL_NAME_LEN]> {
        ffxi_dat::mmb::decrypted_model_name(self.data(id))
    }

    /// The first MMB in DAT file order whose model name is `model`.
    ///
    /// The zone renderer uploads a zone DAT's MMBs in file order and the step 5 binder takes
    /// the first upload with the name. The reference prefers uploads flagged at entry +0xDD;
    /// every weather upload observed was unflagged, and Kuluu does not model the flag.
    pub fn first_mmb_with_model_name(
        &self,
        model: &[u8; MODEL_NAME_LEN],
    ) -> Option<ResourceNodeId> {
        let models = self.mmb_models.get_or_init(|| {
            let mut models = HashMap::new();
            for (id, node) in self.nodes.iter().enumerate() {
                if node.kind != ChunkKind::Mmb as u8 {
                    continue;
                }
                let body = &self.bytes[node.body.clone()];
                if let Some(name) = ffxi_dat::mmb::decrypted_model_name(body) {
                    models.entry(name).or_insert(id as u32);
                }
            }
            models
        });
        models.get(model).copied().map(ResourceNodeId)
    }
}

/// Which tree a resource came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceTier {
    /// The generator's own DAT.
    Local,
    /// DAT 0, the global tree.
    Global,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoundResource {
    pub tier: ResourceTier,
    pub node: ResourceNodeId,
}

/// What a D3m (0x1F) link binds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshLink {
    /// A D3m found by steps 1 to 4. It draws on the D3m path.
    D3m(FoundResource),
    /// Step 5: `found` is the MMB the widening search reached, and `upload` is the first
    /// MMB of the generator's DAT with its model name. It draws on the MMB path.
    MmbFallback {
        found: FoundResource,
        upload: ResourceNodeId,
    },
}

/// The trees a generator's links resolve in: its own DAT, then DAT 0.
#[derive(Clone, Copy)]
pub struct ResourceScopes<'a> {
    pub local: &'a DatResourceTree,
    /// DAT 0. `None` while it is not loaded, which skips step 3.
    pub global: Option<&'a DatResourceTree>,
}

impl<'a> ResourceScopes<'a> {
    pub fn tree(&self, tier: ResourceTier) -> Option<&'a DatResourceTree> {
        match tier {
            ResourceTier::Local => Some(self.local),
            ResourceTier::Global => self.global,
        }
    }

    /// Steps 1 to 4 for a chunk of `kind` called `name`, linked by the chunk at `from`.
    pub fn find(&self, from: ResourceNodeId, kind: u8, name: [u8; 4]) -> Option<FoundResource> {
        if let Some(node) = self.local.find_widening(from, kind, name) {
            return Some(FoundResource {
                tier: ResourceTier::Local,
                node,
            });
        }
        let global = self.global?;
        let syst = global.top_folder(GLOBAL_TOP_FOLDER)?;
        global
            .find_in_folder(syst, kind, name)
            .map(|node| FoundResource {
                tier: ResourceTier::Global,
                node,
            })
    }

    /// Steps 1 to 5 for a D3m link called `name`.
    pub fn resolve_mesh_link(&self, from: ResourceNodeId, name: [u8; 4]) -> Option<MeshLink> {
        if let Some(found) = self.find(from, ChunkKind::D3m as u8, name) {
            return Some(MeshLink::D3m(found));
        }
        self.mmb_fallback(from, name)
    }

    /// Step 5 alone: the MMB fallback of a D3m link called `name`.
    pub fn mmb_fallback(&self, from: ResourceNodeId, name: [u8; 4]) -> Option<MeshLink> {
        let found = self.find(from, ChunkKind::Mmb as u8, name)?;
        let model = self.tree(found.tier)?.mmb_model_name(found.node)?;
        let upload = self.local.first_mmb_with_model_name(&model)?;
        Some(MeshLink::MmbFallback { found, upload })
    }

    /// The folder path of a found resource, for diagnostics.
    pub fn path(&self, found: FoundResource) -> String {
        match self.tree(found.tier) {
            Some(tree) => tree.path(found.node),
            None => String::new(),
        }
    }
}

/// The decoded resource a zone or weather generator draws.
#[derive(Clone, Debug)]
pub enum LinkedMesh {
    D3m(D3m),
    SpriteSheet(ParticleSpriteSheet),
    WeightedMesh(ffxi_dat::weighted_mesh::WeightedMesh),
    Mmb(MmbSpriteMesh),
}

/// A generator's bound mesh and texture, decoded when its set is built.
#[derive(Clone, Debug)]
pub struct ZoneMeshLink {
    pub mesh: LinkedMesh,
    pub texture: Option<DecodedTexture>,
    /// For an MMB with more than one [`MmbSpriteMesh::parts`] or a D3m with more than one
    /// [`D3m::entries`], the texture of each; `texture` is then the first. Empty otherwise.
    pub part_textures: Vec<Option<DecodedTexture>>,
    /// The DAT folder path of the bound mesh chunk, for diagnostics.
    pub source: String,
    /// The bound chunk's byte offset in its DAT.
    pub source_offset: usize,
    /// The D3m the rule binds when Kuluu cannot decode it, so `mesh` is a stand-in.
    pub stand_in_for: Option<String>,
}

pub enum ZoneMeshLookup {
    Linked(Box<ZoneMeshLink>),
    /// The rule binds nothing.
    Unresolved,
    /// A link kind this resolver does not cover, or a bound chunk Kuluu cannot decode. The
    /// caller keeps its name-keyed lookup.
    NotCovered,
}

/// The texture tiers of a mesh found in `tier`: the generator's asset tier, then the tree
/// the mesh came from, searched outward from the mesh chunk.
///
/// The asset tier comes first so that textures the name-keyed lookup already bound do not
/// change. The tree tier serves meshes found outside that asset tier, such as a weather mesh
/// in another folder of the zone DAT. The reference texture lookup order is not recorded.
struct TextureTiers<'a> {
    assets: Option<&'a ActionAssets>,
    tree: Option<(&'a DatResourceTree, ResourceNodeId)>,
}

impl TextureTiers<'_> {
    fn find(
        &self,
        in_assets: impl FnOnce(&ActionAssets) -> Option<DecodedTexture>,
        keys: &[TextureKey<'_>],
    ) -> Option<DecodedTexture> {
        self.assets.and_then(in_assets).or_else(|| {
            let (tree, from) = self.tree?;
            keys.iter()
                .find_map(|&key| tree.find_texture_widening(from, key))
                .and_then(|id| tree.decode_texture(id))
        })
    }
}

/// The texture a mesh, sprite sheet or weighted mesh chunk binds for its raw 16-byte `name`
/// (docs/particle-texture-link-name-resolution-20261220.md).
///
/// Tier 1 searches the subtree of the chunk's enclosing folder. Tier 2 compares the local
/// half against the Imgs the reference registers globally: the direct children of DAT 0
/// `syst/effe` first, then the Imgs of the zone DAT. `scopes.local` is the zone DAT for every
/// caller, and the other DATs of a zone load are not available here. A miss binds nothing.
fn link_texture(
    scopes: &ResourceScopes<'_>,
    found: FoundResource,
    name: Option<[u8; 16]>,
) -> Option<DecodedTexture> {
    let name = name?;
    let tree = scopes.tree(found.tier)?;
    if let Some(id) = tree.find_texture_in_enclosing_folder(found.node, &name) {
        return tree.decode_texture(id);
    }
    let half = ffxi_dat::texture::local_half(&name);
    let in_global = scopes.global.and_then(|global| {
        global
            .find_texture_by_local_half(&half, true)
            .map(|id| (global, id))
    });
    let (owner, id) = in_global.or_else(|| {
        scopes
            .local
            .find_texture_by_local_half(&half, false)
            .map(|id| (scopes.local, id))
    })?;
    owner.decode_texture(id)
}

impl ZoneMeshLookup {
    /// The bound resource in one line, for diagnostics.
    pub fn describe(&self) -> String {
        match self {
            Self::Linked(link) => {
                let kind = match link.mesh {
                    LinkedMesh::D3m(_) => "D3m",
                    LinkedMesh::SpriteSheet(_) => "sprite sheet",
                    LinkedMesh::WeightedMesh(_) => "weighted mesh",
                    LinkedMesh::Mmb(_) => "MMB fallback",
                };
                let stand_in = link
                    .stand_in_for
                    .as_ref()
                    .map(|d3m| format!(", stand-in for undecodable D3m {d3m}"))
                    .unwrap_or_default();
                format!(
                    "{kind} {} (offset {:#x}, {}{stand_in})",
                    link.source,
                    link.source_offset,
                    if link.texture.is_some() {
                        "textured"
                    } else {
                        "untextured"
                    }
                )
            }
            Self::Unresolved => "unresolved".to_string(),
            Self::NotCovered => "name-keyed lookup".to_string(),
        }
    }
}

/// [`link_zone_mesh`] for the generator chunk whose header is at byte `offset` of the scoped
/// DAT. An offset that names no chunk keeps the name-keyed lookup.
pub fn link_zone_mesh_at(
    scopes: &ResourceScopes<'_>,
    offset: usize,
    def: &ParticleGeneratorDef,
    assets: &ActionAssets,
    global_assets: Option<&ActionAssets>,
) -> ZoneMeshLookup {
    match scopes.local.node_at_offset(offset) {
        Some(from) => link_zone_mesh(scopes, from, def, assets, global_assets),
        None => ZoneMeshLookup::NotCovered,
    }
}

/// Binds the mesh that `def`, the generator chunk at `from`, links, by the module rule.
///
/// `assets` is the generator's asset tier and `global_assets` the global effect tier. They
/// supply textures first, as [`TextureTiers`] describes.
pub fn link_zone_mesh(
    scopes: &ResourceScopes<'_>,
    from: ResourceNodeId,
    def: &ParticleGeneratorDef,
    assets: &ActionAssets,
    global_assets: Option<&ActionAssets>,
) -> ZoneMeshLookup {
    let link = match def.mesh_kind {
        ParticleMeshKind::StaticMesh => {
            return link_static_mesh(scopes, from, def.mesh_id, assets, global_assets)
        }
        ParticleMeshKind::SpriteSheet => link_sprite_sheet(scopes, from, def.mesh_id),
        ParticleMeshKind::WeightedMesh => return link_weighted_mesh(scopes, from, def.mesh_id),
        // Ring and null links name no resource.
        ParticleMeshKind::RingMesh | ParticleMeshKind::Null => return ZoneMeshLookup::NotCovered,
    };
    link.map_or(ZoneMeshLookup::Unresolved, |link| {
        ZoneMeshLookup::Linked(Box::new(link))
    })
}

fn texture_tiers<'a>(
    scopes: &ResourceScopes<'a>,
    found: FoundResource,
    assets: &'a ActionAssets,
    global_assets: Option<&'a ActionAssets>,
) -> TextureTiers<'a> {
    TextureTiers {
        assets: match found.tier {
            ResourceTier::Local => Some(assets),
            ResourceTier::Global => global_assets,
        },
        tree: scopes.tree(found.tier).map(|tree| (tree, found.node)),
    }
}

// A bound chunk Kuluu cannot decode keeps the name-keyed lookup, so the generator still draws
// the mesh it drew before this resolver. Drawing nothing would remove a visible effect that
// the reference draws.
fn link_static_mesh(
    scopes: &ResourceScopes<'_>,
    from: ResourceNodeId,
    name: [u8; 4],
    assets: &ActionAssets,
    global_assets: Option<&ActionAssets>,
) -> ZoneMeshLookup {
    let linked = |link: ZoneMeshLink| ZoneMeshLookup::Linked(Box::new(link));
    let undecodable = |path: String| {
        bevy::log::debug!(
            "particle mesh link '{}' binds undecodable {path}; keeping the name-keyed lookup",
            String::from_utf8_lossy(&name)
        );
        ZoneMeshLookup::NotCovered
    };
    let Some(bound) = scopes.resolve_mesh_link(from, name) else {
        return ZoneMeshLookup::Unresolved;
    };
    let upload = match bound {
        MeshLink::D3m(found) => {
            let Some(tree) = scopes.tree(found.tier) else {
                return ZoneMeshLookup::Unresolved;
            };
            match D3m::parse(tree.name(found.node), tree.data(found.node)) {
                Ok(d3m) => return linked(link_d3m(scopes, found, d3m)),
                // Kuluu decodes D3m markers 3, 5 and 6. A chunk with another marker keeps the
                // MMB that step 5 binds, as the earlier name-keyed lookup did.
                Err(_) => {
                    let Some(MeshLink::MmbFallback { upload, .. }) =
                        scopes.mmb_fallback(from, name)
                    else {
                        return undecodable(tree.path(found.node));
                    };
                    let Some(mut link) = link_mmb(scopes, upload, assets, global_assets) else {
                        return undecodable(tree.path(found.node));
                    };
                    link.stand_in_for = Some(tree.path(found.node));
                    return linked(link);
                }
            }
        }
        MeshLink::MmbFallback { upload, .. } => upload,
    };
    // `mmb_sprite_mesh` does not build every MMB, such as DAT 334 `effe/ligh/cut1` 'cho5'.
    link_mmb(scopes, upload, assets, global_assets)
        .map_or_else(|| undecodable(scopes.local.path(upload)), linked)
}

fn link_d3m(scopes: &ResourceScopes<'_>, found: FoundResource, mut d3m: D3m) -> ZoneMeshLink {
    if found.tier == ResourceTier::Global {
        // DAT 0 loads outside the zone load, so its vertex colours keep the raw scale
        // (`EffectFileLoad::OutsideZoneLoad`).
        d3m.keep_raw_vertex_colors();
    }
    let part_textures: Vec<Option<DecodedTexture>> = if d3m.entries.len() > 1 {
        d3m.entries
            .iter()
            .map(|entry| link_texture(scopes, found, entry.texture_name))
            .collect()
    } else {
        Vec::new()
    };
    let texture = match part_textures.first() {
        Some(first) => first.clone(),
        None => link_texture(scopes, found, Some(d3m.texture_name)),
    };
    let (source, source_offset) = match scopes.tree(found.tier) {
        Some(tree) => (tree.path(found.node), tree.offset(found.node)),
        None => (String::new(), 0),
    };
    ZoneMeshLink {
        source,
        source_offset,
        mesh: LinkedMesh::D3m(d3m),
        texture,
        part_textures,
        stand_in_for: None,
    }
}

/// The zone MMB upload that step 5 bound.
fn link_mmb(
    scopes: &ResourceScopes<'_>,
    upload: ResourceNodeId,
    assets: &ActionAssets,
    global_assets: Option<&ActionAssets>,
) -> Option<ZoneMeshLink> {
    let tree = scopes.local;
    let mesh = mmb_sprite_mesh(tree.data(upload))?;
    let found = FoundResource {
        tier: ResourceTier::Local,
        node: upload,
    };
    let resolve = |name: &str| {
        let key = [TextureKey::Name(name)];
        let keys: &[TextureKey<'_>] = if name.is_empty() { &[] } else { &key };
        texture_tiers(scopes, found, assets, global_assets)
            .find(|a| a.images_by_name.get(name).cloned(), keys)
    };
    let part_textures: Vec<Option<DecodedTexture>> = if mesh.parts.len() > 1 {
        mesh.parts
            .iter()
            .map(|part| resolve(&part.texture_name))
            .collect()
    } else {
        Vec::new()
    };
    let texture = match part_textures.first() {
        Some(first) => first.clone(),
        None => resolve(&mesh.texture_name),
    };
    Some(ZoneMeshLink {
        source: tree.path(upload),
        source_offset: tree.offset(upload),
        mesh: LinkedMesh::Mmb(mesh),
        texture,
        part_textures,
        stand_in_for: None,
    })
}

// Link kind 0x1D maps to resource type 0x25 and uses the same widening search as a D3m link
// without the MMB fallback (docs/particle-mesh-lookup-order-observations-20261129.json,
// other_link_types). A bound chunk Kuluu cannot parse keeps the name-keyed lookup, as for D3m.
fn link_weighted_mesh(
    scopes: &ResourceScopes<'_>,
    from: ResourceNodeId,
    name: [u8; 4],
) -> ZoneMeshLookup {
    let Some(found) = scopes.find(from, ChunkKind::WeightedMesh as u8, name) else {
        return ZoneMeshLookup::Unresolved;
    };
    let Some(tree) = scopes.tree(found.tier) else {
        return ZoneMeshLookup::Unresolved;
    };
    let Some(mesh) = ffxi_dat::weighted_mesh::WeightedMesh::parse(tree.data(found.node)) else {
        bevy::log::debug!(
            "particle weighted mesh link '{}' binds undecodable {}; keeping the name-keyed lookup",
            String::from_utf8_lossy(&name),
            tree.path(found.node)
        );
        return ZoneMeshLookup::NotCovered;
    };
    let texture = link_texture(
        scopes,
        found,
        ffxi_dat::weighted_mesh::raw_texture_name(tree.data(found.node)),
    );
    ZoneMeshLookup::Linked(Box::new(ZoneMeshLink {
        source: tree.path(found.node),
        source_offset: tree.offset(found.node),
        mesh: LinkedMesh::WeightedMesh(mesh),
        texture,
        part_textures: Vec::new(),
        stand_in_for: None,
    }))
}

fn link_sprite_sheet(
    scopes: &ResourceScopes<'_>,
    from: ResourceNodeId,
    name: [u8; 4],
) -> Option<ZoneMeshLink> {
    let found = scopes.find(from, ChunkKind::SpriteSheet as u8, name)?;
    let tree = scopes.tree(found.tier)?;
    let sheet = ParticleSpriteSheet::parse(tree.data(found.node))?;
    let texture = link_texture(
        scopes,
        found,
        ffxi_dat::sprite_sheet::raw_texture_name(tree.data(found.node)),
    );
    Some(ZoneMeshLink {
        source: tree.path(found.node),
        source_offset: tree.offset(found.node),
        mesh: LinkedMesh::SpriteSheet(sheet),
        texture,
        part_textures: Vec::new(),
        stand_in_for: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action_assets::{parse_action_bytes, parse_action_tree, EffectFileLoad};

    const GENERATOR: u8 = ChunkKind::Generator as u8;
    const FOLDER: u8 = ChunkKind::Rmp as u8;
    const D3M: u8 = ChunkKind::D3m as u8;
    const MMB: u8 = ChunkKind::Mmb as u8;
    const IMG: u8 = ChunkKind::Img as u8;
    const SOUND: u8 = 0x0A;
    const LIGHT01: &[u8; 16] = b"light01         ";

    fn chunk(out: &mut Vec<u8>, name: &[u8; 4], kind: u8, body: &[u8]) {
        let total = (16 + body.len()).div_ceil(16) * 16;
        let units = (total / 16) as u32;
        out.extend_from_slice(name);
        out.extend_from_slice(&((units << 7) | u32::from(kind)).to_le_bytes());
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(body);
        out.resize(out.len() + total - 16 - body.len(), 0);
    }

    fn end(out: &mut Vec<u8>) {
        chunk(out, b"end ", 0, &[]);
    }

    // An MMB body below version 5 without the swap marker is stored in the clear, so its
    // model name is bytes 16..32 as written.
    fn clear_mmb(model: &[u8; 16]) -> Vec<u8> {
        let mut body = vec![0u8; 48];
        body[16..32].copy_from_slice(model);
        body
    }

    fn node_at(tree: &DatResourceTree, path: &str, kind: u8) -> ResourceNodeId {
        (0..tree.nodes.len() as u32)
            .map(ResourceNodeId)
            .find(|&id| tree.kind(id) == kind && tree.path(id) == path)
            .unwrap_or_else(|| panic!("{path} kind {kind:#04x} is in the tree"))
    }

    // The DAT 227 shape in small: every nearer `ligh` has another type, and the only D3ms sit
    // in a sibling subtree of the DAT root. The second zcry D3m has a one-byte body.
    fn zone_tree() -> DatResourceTree {
        let mut b = Vec::new();
        chunk(&mut b, b"f_qu", FOLDER, &[]);
        chunk(&mut b, b"mode", FOLDER, &[]);
        chunk(&mut b, b"far1", D3M, &[]);
        end(&mut b);
        chunk(&mut b, b"weat", FOLDER, &[]);
        chunk(&mut b, b"thdr", FOLDER, &[]);
        chunk(&mut b, b"lig1", GENERATOR, &[]);
        chunk(&mut b, b"ligh", MMB, &clear_mmb(LIGHT01));
        end(&mut b);
        chunk(&mut b, b"ligt", FOLDER, &[]);
        chunk(&mut b, b"ligh", IMG, &[]);
        chunk(&mut b, b"ligh", SOUND, &[]);
        chunk(&mut b, b"ligh", MMB, &clear_mmb(LIGHT01));
        chunk(&mut b, b"far1", D3M, &[]);
        end(&mut b);
        end(&mut b);
        chunk(&mut b, b"ev01", FOLDER, &[]);
        chunk(&mut b, b"ligh", FOLDER, &[]);
        end(&mut b);
        end(&mut b);
        chunk(&mut b, b"effe", FOLDER, &[]);
        chunk(&mut b, b"zcry", FOLDER, &[]);
        chunk(&mut b, b"ligh", D3M, &[]);
        chunk(&mut b, b"ligh", D3M, &[1]);
        end(&mut b);
        end(&mut b);
        end(&mut b);
        DatResourceTree::new(b)
    }

    // DAT 0 in small: a top folder before `syst` holds the same name, and is never searched.
    fn global_tree() -> DatResourceTree {
        let mut b = Vec::new();
        chunk(&mut b, b"menu", FOLDER, &[]);
        chunk(&mut b, b"glob", D3M, &[]);
        end(&mut b);
        chunk(&mut b, b"syst", FOLDER, &[]);
        chunk(&mut b, b"effe", FOLDER, &[]);
        chunk(&mut b, b"hit1", FOLDER, &[]);
        chunk(&mut b, b"glob", D3M, &[]);
        chunk(&mut b, b"ligh", D3M, &[]);
        end(&mut b);
        end(&mut b);
        end(&mut b);
        chunk(&mut b, b"area", FOLDER, &[]);
        chunk(&mut b, b"only", D3M, &[]);
        end(&mut b);
        DatResourceTree::new(b)
    }

    #[test]
    fn a_nearer_node_of_another_type_never_blocks_an_outer_d3m() {
        let zone = zone_tree();
        let global = global_tree();
        let scopes = ResourceScopes {
            local: &zone,
            global: Some(&global),
        };
        let lig1 = node_at(&zone, "f_qu/weat/thdr/lig1", GENERATOR);
        let found = scopes.find(lig1, D3M, *b"ligh").expect("the zcry D3m");
        assert_eq!(
            found.tier,
            ResourceTier::Local,
            "the zone DAT comes before DAT 0"
        );
        assert_eq!(scopes.path(found), "f_qu/effe/zcry/ligh");
        assert!(
            zone.data(found.node).iter().all(|&b| b == 0),
            "within one scope the first match in file order wins"
        );
        assert_eq!(
            scopes.resolve_mesh_link(lig1, *b"ligh"),
            Some(MeshLink::D3m(found)),
            "a D3m anywhere in the scope chain comes before any MMB"
        );
    }

    #[test]
    fn the_nearest_scope_with_a_match_wins_over_an_earlier_chunk() {
        let zone = zone_tree();
        let scopes = ResourceScopes {
            local: &zone,
            global: None,
        };
        let lig1 = node_at(&zone, "f_qu/weat/thdr/lig1", GENERATOR);
        let found = scopes.find(lig1, D3M, *b"far1").unwrap();
        assert_eq!(
            scopes.path(found),
            "f_qu/weat/ligt/far1",
            "the weat scope holds a far1, so the earlier mode/far1 does not win"
        );
    }

    #[test]
    fn the_global_scope_is_the_syst_top_folder_only() {
        let zone = zone_tree();
        let global = global_tree();
        let scopes = ResourceScopes {
            local: &zone,
            global: Some(&global),
        };
        let lig1 = node_at(&zone, "f_qu/weat/thdr/lig1", GENERATOR);
        let glob = scopes.find(lig1, D3M, *b"glob").unwrap();
        assert_eq!(glob.tier, ResourceTier::Global);
        assert_eq!(scopes.path(glob), "syst/effe/hit1/glob");
        assert_eq!(
            scopes.find(lig1, D3M, *b"only"),
            None,
            "another DAT 0 top folder is not searched"
        );
    }

    // As in DAT 226, ligt comes before thdr in file order. thdr's own MMB is the nearest
    // `ligh`, but the link binds the first MMB with its model name.
    #[test]
    fn the_mmb_fallback_binds_the_first_mmb_with_the_model_name() {
        let mut b = Vec::new();
        chunk(&mut b, b"f_qu", FOLDER, &[]);
        chunk(&mut b, b"weat", FOLDER, &[]);
        chunk(&mut b, b"ligt", FOLDER, &[]);
        chunk(&mut b, b"ligh", MMB, &clear_mmb(LIGHT01));
        end(&mut b);
        chunk(&mut b, b"thdr", FOLDER, &[]);
        chunk(&mut b, b"lig1", GENERATOR, &[]);
        chunk(&mut b, b"ligh", MMB, &clear_mmb(LIGHT01));
        end(&mut b);
        end(&mut b);
        end(&mut b);
        let tree = DatResourceTree::new(b);
        let scopes = ResourceScopes {
            local: &tree,
            global: None,
        };
        let lig1 = node_at(&tree, "f_qu/weat/thdr/lig1", GENERATOR);
        assert_eq!(
            scopes.resolve_mesh_link(lig1, *b"ligh"),
            Some(MeshLink::MmbFallback {
                found: FoundResource {
                    tier: ResourceTier::Local,
                    node: node_at(&tree, "f_qu/weat/thdr/ligh", MMB),
                },
                upload: node_at(&tree, "f_qu/weat/ligt/ligh", MMB),
            })
        );
    }

    struct RealDat {
        zone: DatResourceTree,
        global: DatResourceTree,
        global_assets: ActionAssets,
    }

    fn real_dat(file_id: u32) -> Option<RealDat> {
        let root = ffxi_dat::archive::open_test_install()?;
        let read = |id: u32| {
            let loc = root.resolve(id).ok()?;
            std::fs::read(loc.path_under(&root)).ok()
        };
        let zone = DatResourceTree::new(read(file_id)?);
        let global_bytes = read(crate::action_assets::GLOBAL_EFFECT_DIR_FILE_ID)?;
        let (_s, mut global_assets, _c) = parse_action_bytes(&global_bytes);
        global_assets.apply_d3m_load_context(EffectFileLoad::OutsideZoneLoad);
        Some(RealDat {
            zone,
            global: DatResourceTree::new(global_bytes),
            global_assets,
        })
    }

    impl RealDat {
        fn scopes(&self) -> ResourceScopes<'_> {
            ResourceScopes {
                local: &self.zone,
                global: Some(&self.global),
            }
        }

        /// Links the generator at `path` with the asset tier its spawner uses: the weather
        /// tag's subtree for a `weat/<tag>` generator, the whole DAT otherwise.
        fn link(&self, path: &str) -> (ParticleGeneratorDef, ZoneMeshLookup) {
            let node = node_at(&self.zone, path, GENERATOR);
            let def = ParticleGeneratorDef::parse(self.zone.data(node))
                .unwrap()
                .expect("a particle generator");
            let tree = ffxi_dat::chunk::walk_tree(self.zone.bytes());
            let parts: Vec<&str> = path.split('/').collect();
            let assets = if parts[1] == "weat" {
                let tag: [u8; 4] = parts[2].as_bytes().try_into().unwrap();
                let weat = ffxi_dat::weather::find_weat_type(&tree, tag).unwrap();
                assert_eq!(weat.chunk.name, tag);
                parse_action_tree(weat).1
            } else {
                parse_action_bytes(self.zone.bytes()).1
            };
            let lookup = link_zone_mesh(
                &self.scopes(),
                node,
                &def,
                &assets,
                Some(&self.global_assets),
            );
            (def, lookup)
        }
    }

    const QUFIM_ISLAND_DAT: u32 = 226;
    const BEHEMOTHS_DOMINION_DAT: u32 = 227;
    const ZCRY_LIGH_OFFSET: usize = 0x635d50;
    const ZCRY_LIGH_CHUNK_LEN: usize = 272;
    const DAT_227_THDR_CLOD_OFFSET: usize = 0x4980b0;
    const DAT_226_LIGT_LIGH_OFFSET: usize = 0x9bf360;
    const DAT_226_LIGT_LIGH_CHUNK_LEN: usize = 1632;
    const DAT_226_THDR_LIGH_OFFSET: usize = 0xa0c480;

    // Reference trial bd127: all four lightning generators bind f_qu/effe/zcry/ligh, a D3m in
    // the effe branch, past same-name MMB, Img, sound and folder nodes in nearer scopes.
    #[test]
    fn real_dat_behemoths_dominion_lightning_binds_the_zcry_d3m() {
        let Some(dat) = real_dat(BEHEMOTHS_DOMINION_DAT) else {
            return;
        };
        for path in [
            "f_qu/weat/thdr/lig1",
            "f_qu/weat/ligt/lig1",
            "f_qu/weat/ligt/lig2",
            "f_qu/effe/zcry/lig1",
        ] {
            let (def, lookup) = dat.link(path);
            assert_eq!(&def.mesh_id, b"ligh", "{path}");
            assert_eq!(def.mesh_kind, ParticleMeshKind::StaticMesh, "{path}");
            let ZoneMeshLookup::Linked(link) = lookup else {
                panic!("{path}: {}", lookup.describe());
            };
            assert!(matches!(link.mesh, LinkedMesh::D3m(_)), "{path}: D3m path");
            assert_eq!(link.source, "f_qu/effe/zcry/ligh", "{path}");
            assert_eq!(link.source_offset, ZCRY_LIGH_OFFSET, "{path}");
            let node = dat.zone.node_at_offset(link.source_offset).unwrap();
            assert_eq!(dat.zone.data(node).len() + 16, ZCRY_LIGH_CHUNK_LEN);
        }
    }

    // Reference static rule: no D3m with these names exists in DAT 227 or DAT 0, so they take
    // the MMB fallback. Zone 127 shares one clod_a01 upload; by file order it is weat/thdr's.
    #[test]
    fn real_dat_behemoths_dominion_thunder_bolts_and_clouds_take_the_mmb_fallback() {
        let Some(dat) = real_dat(BEHEMOTHS_DOMINION_DAT) else {
            return;
        };
        for (path, mesh) in [
            ("f_qu/weat/thdr/thd1", *b"thun"),
            ("f_qu/weat/thdr/thd2", *b"thu1"),
            ("f_qu/weat/thdr/cld1", *b"clod"),
            ("f_qu/weat/thdr/cld2", *b"clod"),
        ] {
            let (def, lookup) = dat.link(path);
            assert_eq!(def.mesh_id, mesh, "{path}");
            let node = node_at(&dat.zone, path, GENERATOR);
            let Some(MeshLink::MmbFallback { upload, .. }) =
                dat.scopes().resolve_mesh_link(node, mesh)
            else {
                panic!("{path} takes the MMB fallback");
            };
            if mesh == *b"clod" {
                assert_eq!(dat.zone.offset(upload), DAT_227_THDR_CLOD_OFFSET, "{path}");
            }
            let ZoneMeshLookup::Linked(link) = lookup else {
                panic!("{path}: {}", lookup.describe());
            };
            assert!(matches!(link.mesh, LinkedMesh::Mmb(_)), "{path}: mesh path");
        }
    }

    // Reference trial qi126: DAT 226 has no D3m `ligh`. The widening MMB search finds thdr's own
    // light01, and the binder takes the first light01 in file order, weat/ligt/ligh.
    #[test]
    fn real_dat_qufim_thunder_lightning_binds_the_first_light01_mmb() {
        let Some(dat) = real_dat(QUFIM_ISLAND_DAT) else {
            return;
        };
        let path = "f_qu/weat/thdr/lig1";
        let node = node_at(&dat.zone, path, GENERATOR);
        let Some(MeshLink::MmbFallback { found, upload }) =
            dat.scopes().resolve_mesh_link(node, *b"ligh")
        else {
            panic!("{path} takes the MMB fallback");
        };
        assert_eq!(found.tier, ResourceTier::Local);
        assert_eq!(dat.zone.offset(found.node), DAT_226_THDR_LIGH_OFFSET);
        assert_eq!(dat.zone.offset(upload), DAT_226_LIGT_LIGH_OFFSET);
        assert_eq!(
            dat.zone.data(upload).len() + 16,
            DAT_226_LIGT_LIGH_CHUNK_LEN
        );
        assert_eq!(dat.zone.mmb_model_name(upload), Some(*LIGHT01));

        let (_def, lookup) = dat.link(path);
        let ZoneMeshLookup::Linked(link) = lookup else {
            panic!("{path}: {}", lookup.describe());
        };
        assert!(matches!(link.mesh, LinkedMesh::Mmb(_)), "mesh path");
        assert_eq!(link.source, "f_qu/weat/ligt/ligh");
        assert_eq!(link.source_offset, DAT_226_LIGT_LIGH_OFFSET);
    }

    // Port Bastok's lamp generators link `lita`, which their folder ships as a marker-3 D3m and
    // as an MMB of other colours. The rule binds the D3m.
    #[test]
    fn real_dat_port_bastok_lamps_draw_the_marker_3_d3m() {
        const PORT_BASTOK_DAT: u32 = 336;
        let Some(dat) = real_dat(PORT_BASTOK_DAT) else {
            return;
        };
        let path = "t_ba/effe/ligh/lb00";
        let node = node_at(&dat.zone, path, GENERATOR);
        let Some(MeshLink::D3m(found)) = dat.scopes().resolve_mesh_link(node, *b"lita") else {
            panic!("{path} binds a D3m");
        };
        assert_eq!(dat.scopes().path(found), "t_ba/effe/ligh/lita");
        let (_def, lookup) = dat.link(path);
        let ZoneMeshLookup::Linked(link) = lookup else {
            panic!("{path}: {}", lookup.describe());
        };
        let LinkedMesh::D3m(d3m) = &link.mesh else {
            panic!("{path}: D3m mesh path");
        };
        assert_eq!(d3m.num_triangles, 30);
        assert_eq!(link.stand_in_for, None);
    }

    // A bound MMB that Kuluu's mesh builder rejects keeps the name-keyed lookup, so these
    // Bastok Markets effects still draw. The rule alone would leave them with no mesh.
    #[test]
    fn real_dat_bastok_markets_unbuildable_mmbs_keep_the_name_keyed_lookup() {
        const BASTOK_MARKETS_DAT: u32 = 334;
        let Some(dat) = real_dat(BASTOK_MARKETS_DAT) else {
            return;
        };
        for path in [
            "t_ba/effe/ligh/cut1",
            "t_ba/effe/ligh/cut2",
            "t_ba/effe/mizu/muz1",
        ] {
            let (_def, lookup) = dat.link(path);
            assert!(
                matches!(lookup, ZoneMeshLookup::NotCovered),
                "{path}: {}",
                lookup.describe()
            );
        }
    }

    // East Ronfaure's jumping-fish generators (f_ro/effe/sakn) link weighted meshes mgyj and
    // mgyi that sit in the sibling effe folder. The widening search reaches the parent scope;
    // the generator's own folder holds no 0x25 chunk.
    #[test]
    fn real_dat_east_ronfaure_sakn_fish_bind_weighted_meshes() {
        const EAST_RONFAURE_DAT: u32 = 201;
        let Some(dat) = real_dat(EAST_RONFAURE_DAT) else {
            return;
        };
        for (path, mesh) in [
            ("f_ro/effe/sakn/gyj2", *b"mgyj"),
            ("f_ro/effe/sakn/gyj4", *b"mgyj"),
            ("f_ro/effe/sakn/gyi5", *b"mgyi"),
            ("f_ro/effe/sakn/gi14", *b"mgyi"),
        ] {
            let (def, lookup) = dat.link(path);
            assert_eq!(def.mesh_kind, ParticleMeshKind::WeightedMesh, "{path}");
            assert_eq!(def.mesh_id, mesh, "{path}");
            let ZoneMeshLookup::Linked(link) = lookup else {
                panic!("{path}: {}", lookup.describe());
            };
            assert!(
                matches!(link.mesh, LinkedMesh::WeightedMesh(_)),
                "{path}: {}",
                link.source
            );
            let expected = format!("f_ro/effe/{}", String::from_utf8_lossy(&mesh).trim_end());
            assert_eq!(link.source, expected, "{path}");
            assert!(link.texture.is_some(), "{path}: texture skij");
        }
    }

    // The header-only model name must agree with the full decrypt on every shipped MMB layout.
    #[test]
    fn real_dat_model_names_match_the_full_decrypt() {
        let Some(dat) = real_dat(QUFIM_ISLAND_DAT) else {
            return;
        };
        let mut checked = 0;
        for id in (0..dat.zone.nodes.len() as u32).map(ResourceNodeId) {
            if dat.zone.kind(id) != MMB {
                continue;
            }
            let full = ffxi_dat::mmb::decrypt(dat.zone.data(id)).unwrap();
            assert_eq!(
                dat.zone.mmb_model_name(id).map(|n| n.to_vec()),
                full.get(16..32).map(<[u8]>::to_vec),
                "{}",
                dat.zone.path(id)
            );
            checked += 1;
        }
        assert!(checked > 100, "{checked} MMBs");
    }

    fn img_body(name: &[u8; 16]) -> Vec<u8> {
        let mut body = vec![0xA1];
        body.extend_from_slice(name);
        body
    }

    #[test]
    fn tier_1_texture_search_stays_in_the_first_enclosing_folder_subtree() {
        const NAME: &[u8; 16] = b"eff     aur1    ";
        let mut b = Vec::new();
        chunk(&mut b, b"mt_e", FOLDER, &[]);
        chunk(&mut b, b"war0", FOLDER, &[]);
        chunk(&mut b, b"fir2", D3M, &[]);
        chunk(&mut b, b"aur1", IMG, &img_body(NAME));
        chunk(&mut b, b"aur2", IMG, &img_body(NAME));
        end(&mut b);
        chunk(&mut b, b"mnk0", FOLDER, &[]);
        chunk(&mut b, b"aur1", IMG, &img_body(NAME));
        end(&mut b);
        chunk(&mut b, b"aur0", IMG, &img_body(b"eff     only    "));
        end(&mut b);
        let tree = DatResourceTree::new(b);
        let from = node_at(&tree, "mt_e/war0/fir2", D3M);
        let found = tree
            .find_texture_in_enclosing_folder(from, NAME)
            .expect("bound");
        assert_eq!(tree.path(found), "mt_e/war0/aur1");
        assert_eq!(
            tree.find_texture_in_enclosing_folder(from, b"eff     only    "),
            None,
            "an Img in a parent folder is out of scope"
        );
        let high = b"eff     \x83\x8c      ";
        let mut c = Vec::new();
        chunk(&mut c, b"fold", FOLDER, &[]);
        chunk(&mut c, b"mesh", D3M, &[]);
        chunk(&mut c, b"img1", IMG, &img_body(high));
        end(&mut c);
        let tree = DatResourceTree::new(c);
        let from = node_at(&tree, "fold/mesh", D3M);
        assert_eq!(tree.find_texture_in_enclosing_folder(from, high), None);
        assert!(tree
            .find_texture_by_local_half(&high[8..].try_into().unwrap(), false)
            .is_some());
    }

    fn install_dat(path: &str) -> Option<Vec<u8>> {
        let root = ffxi_dat::archive::open_test_install()?;
        std::fs::read(root.root().join(path)).ok()
    }

    fn mesh_chunk_at(tree: &DatResourceTree, path: &str) -> (ResourceNodeId, [u8; 16]) {
        let id = (0..tree.nodes.len() as u32)
            .map(ResourceNodeId)
            .find(|&id| tree.path(id) == path && matches!(tree.kind(id), 0x1F | 0x21 | 0x25))
            .unwrap_or_else(|| panic!("{path} is a mesh chunk"));
        let name = match tree.kind(id) {
            0x1F => ffxi_dat::d3m::raw_texture_name(tree.data(id)),
            0x21 => ffxi_dat::sprite_sheet::raw_texture_name(tree.data(id)),
            _ => ffxi_dat::weighted_mesh::raw_texture_name(tree.data(id)),
        };
        (id, name.expect("a texture name"))
    }

    // docs/particle-texture-link-name-resolution-20261220.md, Examples.
    #[test]
    fn real_dat_war0_aura_binds_the_nearest_folder_img() {
        let Some(bytes) = install_dat("ROM/259/100.DAT") else {
            return;
        };
        let tree = DatResourceTree::new(bytes.clone());
        let (from, name) = mesh_chunk_at(&tree, "mt_e/war0/fir2");
        assert_eq!(&name, b"eff     aur1    ");
        let bound = tree
            .find_texture_in_enclosing_folder(from, &name)
            .expect("tier 1");
        assert_eq!(tree.path(bound), "mt_e/war0/aur1");
        let (_, assets, _) = parse_action_bytes(&bytes);
        let link = assets
            .texture_links
            .get(ChunkKind::SpriteSheet, *b"war0", *b"fir2")
            .or_else(|| assets.texture_links.get(ChunkKind::D3m, *b"war0", *b"fir2"))
            .expect("link");
        let expected = tree.decode_texture(bound).expect("decodes");
        assert_eq!(link.tier1.as_ref().expect("tier 1").rgba, expected.rgba);
    }

    #[test]
    fn real_dat_rifu_binds_syst_effe_and_clouds_follow_the_zone_load_rule() {
        let (Some(global), Some(rifu), Some(zone26), Some(zone29)) = (
            install_dat("ROM/0/0.DAT"),
            install_dat("ROM/350/34.DAT"),
            install_dat("ROM4/0/26.DAT"),
            install_dat("ROM4/0/29.DAT"),
        ) else {
            return;
        };
        let global = DatResourceTree::new(global);
        let bound = |local: &DatResourceTree, path: &str| {
            let scopes = ResourceScopes {
                local,
                global: Some(&global),
            };
            let (from, name) = mesh_chunk_at(local, path);
            let found = FoundResource {
                tier: ResourceTier::Local,
                node: from,
            };
            let texture = link_texture(&scopes, found, Some(name));
            let tier2 = global
                .find_texture_by_local_half(&ffxi_dat::texture::local_half(&name), true)
                .map(|id| global.path(id));
            (texture.is_some(), tier2, name)
        };
        let rifu = DatResourceTree::new(rifu);
        let (textured, tier2, name) = bound(&rifu, "eis_/rifu");
        assert_eq!(&name, b"eisyou3 ei31    ");
        assert!(textured);
        assert_eq!(tier2.as_deref(), Some("syst/effe/ei31"));

        let zone26 = DatResourceTree::new(zone26);
        let (textured, tier2, name) = bound(&zone26, "d_at/weat/clod/cld1");
        assert_eq!(&name, b"clo1    kumori  ");
        assert!(!textured, "no Img carries `kumori`, and no chunk id tier");
        assert_eq!(tier2, None);

        let zone29 = DatResourceTree::new(zone29);
        let (textured, _, _) = bound(&zone29, "d_at/weat/clod/cld1");
        assert!(textured);
        let half = ffxi_dat::texture::local_half(b"clo1    kumori  ");
        let first = zone29
            .find_texture_by_local_half(&half, false)
            .expect("zone Img");
        assert_eq!(zone29.path(first), "d_at/weat/thdr/kumo");
    }
}
