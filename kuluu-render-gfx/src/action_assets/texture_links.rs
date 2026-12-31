//! The texture a mesh, sprite-sheet or weighted-mesh chunk of an action DAT binds.
//!
//! Resolved by the reference rule in docs/particle-texture-link-name-resolution-20261220.md:
//! tier 1 is the first Img, in file order, in the subtree of the chunk's enclosing folder whose
//! raw 16-byte name equals the link name. Tier 2 is a local-half match against the Imgs the
//! reference registers globally. Tier 1 is fixed per DAT, so it is resolved once at parse time.
//! Tier 2 depends on which other files are loaded, so a [`TextureLink`] keeps the pieces and
//! [`ActionAssets::mesh_texture`] applies it.

use std::collections::HashMap;
use std::sync::Arc;

use ffxi_dat::chunk::ChunkNode;
use ffxi_dat::scheduler::NO_LOCAL_DIR;
use ffxi_dat::texture::{img_raw_name, link_name_matches_img, local_half, DecodedTexture};
use ffxi_dat::ChunkKind;

use super::ActionAssets;

/// What one mesh chunk's texture name resolved to inside its own DAT.
#[derive(Debug, Clone)]
pub struct TextureLink {
    /// The raw link name.
    pub name: [u8; 16],
    /// The tier 1 match.
    pub tier1: Option<Arc<DecodedTexture>>,
    /// The first Img of the DAT with this local half. Tier 2 reaches it only when the DAT
    /// loads as part of a zone load.
    pub zone_local_half: Option<Arc<DecodedTexture>>,
    /// The links of the materials that a D3m lists after its first, in list order.
    pub later: Vec<TextureLink>,
}

/// The texture links of one DAT, under the keys its mesh maps use.
#[derive(Debug, Clone, Default)]
pub struct TextureLinks {
    /// By (chunk kind, containing directory, chunk name). A later chunk replaces an earlier
    /// one, except for weighted meshes, as the mesh maps do.
    pub by_dir: HashMap<(u8, [u8; 4], [u8; 4]), TextureLink>,
    /// By (chunk kind, chunk name), the last chunk winning, as the flat mesh maps do.
    pub flat: HashMap<(u8, [u8; 4]), TextureLink>,
    /// The direct Img children of `syst/effe`, in file order, by local half.
    pub effect_folder: Vec<([u8; 8], Arc<DecodedTexture>)>,
    /// Set when the file is read as part of a zone load, which registers all its Imgs for
    /// tier 2.
    pub zone_load: bool,
}

struct ImgRecord<'a> {
    folders: Vec<u32>,
    name: [u8; 16],
    body: &'a [u8],
    effect_child: bool,
}

struct LinkRecord {
    kind: u8,
    dir: [u8; 4],
    name: [u8; 4],
    folder: Option<u32>,
    link: [u8; 16],
    later: Vec<[u8; 16]>,
}

#[derive(Default)]
struct Collected<'a> {
    imgs: Vec<ImgRecord<'a>>,
    links: Vec<LinkRecord>,
    next_folder: u32,
}

fn link_name(kind: ChunkKind, body: &[u8]) -> Option<[u8; 16]> {
    match kind {
        ChunkKind::D3m => ffxi_dat::d3m::raw_texture_name(body),
        ChunkKind::SpriteSheet => ffxi_dat::sprite_sheet::raw_texture_name(body),
        ChunkKind::WeightedMesh => ffxi_dat::weighted_mesh::raw_texture_name(body),
        _ => None,
    }
}

fn collect<'a>(
    node: &ChunkNode<'a>,
    dir: [u8; 4],
    folders: &mut Vec<([u8; 4], u32)>,
    out: &mut Collected<'a>,
) {
    let chunk = &node.chunk;
    let is_dir = chunk.kind == ChunkKind::Rmp as u8;
    let mut dir = dir;
    if is_dir {
        folders.push((chunk.name, out.next_folder));
        out.next_folder += 1;
        dir = chunk.name;
    } else if let Some(kind) = ChunkKind::from_u8(chunk.kind) {
        if kind == ChunkKind::Img {
            if let Some(name) = img_raw_name(chunk.data) {
                let effect_child = matches!(
                    folders.as_slice(),
                    [.., (top, _), (effe, _)] if *top == *b"syst" && *effe == *b"effe"
                );
                out.imgs.push(ImgRecord {
                    folders: folders.iter().map(|&(_, id)| id).collect(),
                    name,
                    body: chunk.data,
                    effect_child,
                });
            }
        } else if let Some(link) = link_name(kind, chunk.data) {
            out.links.push(LinkRecord {
                kind: chunk.kind,
                dir,
                name: chunk.name,
                folder: folders.last().map(|&(_, id)| id),
                link,
                later: match kind {
                    ChunkKind::D3m => ffxi_dat::d3m::later_texture_names(chunk.data),
                    _ => Vec::new(),
                },
            });
        }
    }
    for child in &node.children {
        collect(child, dir, folders, out);
    }
    if is_dir {
        folders.pop();
    }
}

/// The first Img, in file order, of each local half.
fn first_by_half(imgs: &[ImgRecord<'_>]) -> HashMap<[u8; 8], usize> {
    let mut by_half = HashMap::new();
    for (at, img) in imgs.iter().enumerate() {
        by_half.entry(local_half(&img.name)).or_insert(at);
    }
    by_half
}

impl TextureLinks {
    /// Resolves the texture links of every mesh, sprite-sheet and weighted-mesh chunk below
    /// `node`.
    pub fn resolve(node: &ChunkNode<'_>) -> Self {
        let mut found = Collected::default();
        collect(node, NO_LOCAL_DIR, &mut Vec::new(), &mut found);
        let mut by_name: HashMap<[u8; 16], Vec<usize>> = HashMap::new();
        let by_half = first_by_half(&found.imgs);
        for (at, img) in found.imgs.iter().enumerate() {
            by_name.entry(img.name).or_default().push(at);
        }
        let mut decoded: HashMap<usize, Option<Arc<DecodedTexture>>> = HashMap::new();
        let mut decode = |at: usize| {
            decoded
                .entry(at)
                .or_insert_with(|| {
                    ffxi_dat::texture::decode_texture(found.imgs[at].body)
                        .ok()
                        .map(Arc::new)
                })
                .clone()
        };
        let mut links = Self::default();
        for img in found
            .imgs
            .iter()
            .enumerate()
            .filter(|(_, i)| i.effect_child)
        {
            if let Some(tex) = decode(img.0) {
                links.effect_folder.push((local_half(&img.1.name), tex));
            }
        }
        let mut bind = |name: &[u8; 16], folder: Option<u32>| {
            let tier1 = by_name
                .get(name)
                .and_then(|ids| {
                    ids.iter().copied().find(|&at| {
                        let img = &found.imgs[at];
                        link_name_matches_img(name, &img.name)
                            && folder.is_none_or(|folder| img.folders.contains(&folder))
                    })
                })
                .and_then(&mut decode);
            let zone_local_half = by_half
                .get(&local_half(name))
                .copied()
                .and_then(&mut decode);
            TextureLink {
                name: *name,
                tier1,
                zone_local_half,
                later: Vec::new(),
            }
        };
        for record in &found.links {
            let mut link = bind(&record.link, record.folder);
            for name in &record.later {
                link.later.push(bind(name, record.folder));
            }
            let weighted = record.kind == ChunkKind::WeightedMesh as u8;
            let key = (record.kind, record.dir, record.name);
            if weighted {
                links.by_dir.entry(key).or_insert_with(|| link.clone());
            } else {
                links.by_dir.insert(key, link.clone());
            }
            links.flat.insert((record.kind, record.name), link);
        }
        links
    }

    /// Searches the whole zone DAT for each link's `zone_local_half`. Links resolved below one
    /// folder of `zone` saw that folder's Imgs alone, but a zone load registers them all.
    pub fn widen_zone_local_halves(&mut self, zone: &ChunkNode<'_>) {
        let mut found = Collected::default();
        collect(zone, NO_LOCAL_DIR, &mut Vec::new(), &mut found);
        let by_half = first_by_half(&found.imgs);
        let mut decoded: HashMap<usize, Option<Arc<DecodedTexture>>> = HashMap::new();
        let mut widen = |link: &mut TextureLink| {
            link.zone_local_half = by_half.get(&local_half(&link.name)).and_then(|&at| {
                decoded
                    .entry(at)
                    .or_insert_with(|| {
                        ffxi_dat::texture::decode_texture(found.imgs[at].body)
                            .ok()
                            .map(Arc::new)
                    })
                    .clone()
            });
        };
        for link in self.by_dir.values_mut().chain(self.flat.values_mut()) {
            widen(link);
            link.later.iter_mut().for_each(&mut widen);
        }
    }

    /// The link of the chunk of `kind` called `name`: the one in `dir`, else the flat one.
    pub fn get(&self, kind: ChunkKind, dir: [u8; 4], name: [u8; 4]) -> Option<&TextureLink> {
        self.by_dir
            .get(&(kind as u8, dir, name))
            .or_else(|| self.flat.get(&(kind as u8, name)))
    }
}

impl ActionAssets {
    /// The texture the mesh chunk of `kind` called `name` binds, where `global` is DAT 0.
    ///
    /// Tier 1 first. Tier 2 then takes the first Img of the registry whose local half equals
    /// the link's: DAT 0 `syst/effe`, then this DAT when it loads as part of a zone load. A miss
    /// binds nothing.
    pub fn mesh_texture<'a>(
        &'a self,
        global: Option<&'a ActionAssets>,
        kind: ChunkKind,
        local_dir: [u8; 4],
        name: [u8; 4],
    ) -> Option<&'a DecodedTexture> {
        self.mesh_entry_texture(global, kind, local_dir, name, 0)
    }

    /// [`Self::mesh_texture`] for the material at `entry` in the list of a D3m. Each material
    /// resolves by itself, so a miss leaves the others bound.
    pub fn mesh_entry_texture<'a>(
        &'a self,
        global: Option<&'a ActionAssets>,
        kind: ChunkKind,
        local_dir: [u8; 4],
        name: [u8; 4],
        entry: usize,
    ) -> Option<&'a DecodedTexture> {
        let first = self.texture_links.get(kind, local_dir, name)?;
        let link = match entry.checked_sub(1) {
            Some(later) => first.later.get(later)?,
            None => first,
        };
        if let Some(tier1) = &link.tier1 {
            return Some(tier1);
        }
        let half = local_half(&link.name);
        let effect = |a: &'a ActionAssets| {
            a.texture_links
                .effect_folder
                .iter()
                .find(|(h, _)| *h == half)
                .map(|(_, tex)| tex)
        };
        global
            .and_then(effect)
            .or_else(|| effect(self))
            .or_else(|| {
                self.texture_links
                    .zone_load
                    .then_some(link.zone_local_half.as_ref())
                    .flatten()
            })
            .map(Arc::as_ref)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOLDER: u8 = ChunkKind::Rmp as u8;
    const IMG: u8 = ChunkKind::Img as u8;
    const SHEET: u8 = ChunkKind::SpriteSheet as u8;
    const RED: u16 = 0xF800;
    const GREEN: u16 = 0x07E0;
    const BLUE: u16 = 0x001F;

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

    /// A 4x4 DXT1 Img named `name` whose texels all read `color`.
    fn img(out: &mut Vec<u8>, id: &[u8; 4], name: &[u8; 16], color: u16) {
        let mut body = vec![0u8; 0x45];
        body[0] = 0xA1;
        body[1..17].copy_from_slice(name);
        body[0x15..0x19].copy_from_slice(&4i32.to_le_bytes());
        body[0x19..0x1D].copy_from_slice(&4i32.to_le_bytes());
        body[0x39..0x3D].copy_from_slice(b"1TXD");
        body.extend_from_slice(&color.to_le_bytes());
        body.extend_from_slice(&[0; 6]);
        chunk(out, id, IMG, &body);
    }

    fn sheet(out: &mut Vec<u8>, id: &[u8; 4], name: &[u8; 16]) {
        let mut body = vec![0u8; 32];
        body[8..24].copy_from_slice(name);
        chunk(out, id, SHEET, &body);
    }

    fn links(dat: &[u8]) -> TextureLinks {
        TextureLinks::resolve(&ffxi_dat::chunk::walk_tree(dat))
    }

    fn texel(tex: &DecodedTexture) -> u8 {
        // The red, green and blue 565 channels land in distinct rgba bytes.
        tex.rgba.iter().take(3).position(|&c| c > 200).unwrap() as u8
    }

    const RED_TEXEL: u8 = 0;
    const GREEN_TEXEL: u8 = 1;

    const AURA: &[u8; 16] = b"eff     aur1    ";

    /// A D3m without triangles that lists `names`.
    fn mesh(out: &mut Vec<u8>, id: &[u8; 4], names: &[&[u8; 16]]) {
        let mut body = vec![0u8; ffxi_dat::d3m::material_table_offset(names.len(), 0)];
        body[0] = ffxi_dat::d3m::D3M_MAGIC as u8;
        body[4] = names.len() as u8;
        for name in names {
            body.extend_from_slice(name.as_slice());
        }
        chunk(out, id, ChunkKind::D3m as u8, &body);
    }

    // The card `c1  ` of ROM/265/33.DAT in small, with a second name that no Img holds.
    #[test]
    fn each_material_of_a_mesh_binds_its_own_img() {
        const FRONT: &[u8; 16] = b"cor_cd01c0      ";
        const LOST: &[u8; 16] = b"cor_cd01xx      ";
        const NUMERAL: &[u8; 16] = b"cor_cd01j1      ";
        let mut b = Vec::new();
        chunk(&mut b, b"cor_", FOLDER, &[]);
        img(&mut b, b"cd01", FRONT, RED);
        img(&mut b, b"cd02", NUMERAL, GREEN);
        mesh(&mut b, b"c1  ", &[FRONT, LOST, NUMERAL]);
        end(&mut b);
        let assets = ActionAssets {
            texture_links: links(&b),
            ..Default::default()
        };
        let bound = |entry| {
            assets
                .mesh_entry_texture(None, ChunkKind::D3m, *b"cor_", *b"c1  ", entry)
                .map(texel)
        };
        assert_eq!(
            [0, 1, 2, 3].map(bound),
            [Some(RED_TEXEL), None, Some(GREEN_TEXEL), None]
        );
    }

    // ROM/259/100.DAT in small: `war0/fir2` names `aur1`, and the Img of that name sits in
    // `war0` before the one in `mnk0`.
    #[test]
    fn tier_1_binds_the_first_img_in_the_enclosing_folder_subtree() {
        let mut b = Vec::new();
        chunk(&mut b, b"mt_e", FOLDER, &[]);
        chunk(&mut b, b"mnk0", FOLDER, &[]);
        img(&mut b, b"aur1", AURA, GREEN);
        end(&mut b);
        chunk(&mut b, b"war0", FOLDER, &[]);
        sheet(&mut b, b"fir2", AURA);
        img(&mut b, b"aur1", AURA, RED);
        img(&mut b, b"aur2", AURA, BLUE);
        end(&mut b);
        chunk(&mut b, b"drg0", FOLDER, &[]);
        img(&mut b, b"aur1", AURA, BLUE);
        end(&mut b);
        end(&mut b);
        let links = links(&b);
        let link = links
            .get(ChunkKind::SpriteSheet, *b"war0", *b"fir2")
            .expect("link");
        assert_eq!(texel(link.tier1.as_ref().expect("tier 1")), RED_TEXEL);
    }

    // Tier 1 never widens: an Img in a parent folder or a sibling does not bind.
    #[test]
    fn tier_1_does_not_widen_to_the_parent_folder() {
        let mut b = Vec::new();
        chunk(&mut b, b"mt_e", FOLDER, &[]);
        img(&mut b, b"aur1", AURA, GREEN);
        chunk(&mut b, b"war0", FOLDER, &[]);
        sheet(&mut b, b"fir2", AURA);
        end(&mut b);
        end(&mut b);
        let links = links(&b);
        let link = links
            .get(ChunkKind::SpriteSheet, *b"war0", *b"fir2")
            .expect("link");
        assert!(link.tier1.is_none());
    }

    // A name byte of 0x80 or above never matches in tier 1, even against an equal Img name.
    #[test]
    fn tier_1_never_matches_a_name_with_a_high_byte() {
        let name = b"at_i    \x83\x8c\x83\x41    ";
        let mut b = Vec::new();
        chunk(&mut b, b"at_i", FOLDER, &[]);
        sheet(&mut b, b"rh  ", name);
        img(&mut b, b"rh  ", name, RED);
        end(&mut b);
        let links = links(&b);
        let link = links
            .get(ChunkKind::SpriteSheet, *b"at_i", *b"rh  ")
            .expect("link");
        assert!(link.tier1.is_none());
    }

    // ROM/350/34.DAT in small: `eis_/rifu` misses tier 1 and its local half is held by a
    // same-DAT Img and by DAT 0 `syst/effe`. DAT 0 comes first in the registry.
    #[test]
    fn tier_2_binds_the_effect_folder_before_the_own_dat() {
        let name = b"eisyou3 ei31    ";
        let mut zone = Vec::new();
        chunk(&mut zone, b"eis_", FOLDER, &[]);
        sheet(&mut zone, b"rifu", name);
        img(&mut zone, b"ei31", b"eis_mteoei31    ", GREEN);
        end(&mut zone);
        let mut dat0 = Vec::new();
        chunk(&mut dat0, b"syst", FOLDER, &[]);
        chunk(&mut dat0, b"effe", FOLDER, &[]);
        img(&mut dat0, b"ei31", b"eisyou3 ei31    ", RED);
        chunk(&mut dat0, b"deep", FOLDER, &[]);
        img(&mut dat0, b"ei31", b"nested  ei31    ", BLUE);
        end(&mut dat0);
        end(&mut dat0);
        end(&mut dat0);
        let mut local = ActionAssets {
            texture_links: links(&zone),
            ..Default::default()
        };
        let global = ActionAssets {
            texture_links: links(&dat0),
            ..Default::default()
        };
        assert_eq!(global.texture_links.effect_folder.len(), 1);
        let bound = |local: &ActionAssets| {
            local
                .mesh_texture(Some(&global), ChunkKind::SpriteSheet, *b"eis_", *b"rifu")
                .map(texel)
        };
        assert_eq!(bound(&local), Some(RED_TEXEL));
        local.texture_links.zone_load = true;
        assert_eq!(bound(&local), Some(RED_TEXEL));
        // Without DAT 0, only a zone-load DAT binds its own Img by local half.
        let mut own = |zone_load: bool| {
            local.texture_links.zone_load = zone_load;
            local
                .mesh_texture(None, ChunkKind::SpriteSheet, *b"eis_", *b"rifu")
                .map(texel)
        };
        assert_eq!(own(false), None);
        assert_eq!(own(true), Some(GREEN_TEXEL));
    }

    // Links resolved below one weather folder still take the zone DAT's first Img.
    #[test]
    fn tier_2_of_a_subtree_searches_the_whole_zone_dat() {
        let mut b = Vec::new();
        chunk(&mut b, b"weat", FOLDER, &[]);
        chunk(&mut b, b"suny", FOLDER, &[]);
        img(&mut b, b"kumo", b"suny    kumori  ", RED);
        end(&mut b);
        chunk(&mut b, b"fine", FOLDER, &[]);
        sheet(&mut b, b"suns", b"fin1    kumori  ");
        sheet(&mut b, b"moon", b"fin1    nowhere ");
        img(&mut b, b"kumo", b"fine    kumori  ", GREEN);
        end(&mut b);
        end(&mut b);
        let tree = ffxi_dat::chunk::walk_tree(&b);
        fn folder<'t, 'a>(node: &'t ChunkNode<'a>, name: &[u8; 4]) -> Option<&'t ChunkNode<'a>> {
            if node.chunk.name == *name {
                return Some(node);
            }
            node.children.iter().find_map(|child| folder(child, name))
        }
        let mut links = TextureLinks::resolve(folder(&tree, b"fine").expect("fine"));
        let half = |links: &TextureLinks, name| {
            links
                .get(ChunkKind::SpriteSheet, *b"fine", name)
                .and_then(|link| link.zone_local_half.as_deref().map(texel))
        };
        assert_eq!(half(&links, *b"suns"), Some(GREEN_TEXEL));
        links.widen_zone_local_halves(&tree);
        assert_eq!(half(&links, *b"suns"), Some(RED_TEXEL));
        assert_eq!(half(&links, *b"moon"), None);
    }

    // The first same-DAT Img with the local half wins, and the chunk id of an Img is no name.
    #[test]
    fn tier_2_takes_the_first_zone_img_and_has_no_chunk_id_tier() {
        let mut b = Vec::new();
        chunk(&mut b, b"weat", FOLDER, &[]);
        chunk(&mut b, b"clod", FOLDER, &[]);
        sheet(&mut b, b"cld1", b"clo1    kumori  ");
        sheet(&mut b, b"cld2", b"clo1    nowhere ");
        end(&mut b);
        chunk(&mut b, b"thdr", FOLDER, &[]);
        img(&mut b, b"kumo", b"thdr    kumori  ", RED);
        chunk(&mut b, b"kmi2", FOLDER, &[]);
        img(&mut b, b"kumo", b"kaminarikumori  ", GREEN);
        end(&mut b);
        end(&mut b);
        end(&mut b);
        let mut assets = ActionAssets {
            texture_links: links(&b),
            ..Default::default()
        };
        assets.texture_links.zone_load = true;
        let bound = |name| {
            assets
                .mesh_texture(None, ChunkKind::SpriteSheet, *b"clod", name)
                .map(texel)
        };
        assert_eq!(bound(*b"cld1"), Some(RED_TEXEL));
        assert_eq!(bound(*b"cld2"), None, "the chunk id `nowh` binds nothing");
    }
}
