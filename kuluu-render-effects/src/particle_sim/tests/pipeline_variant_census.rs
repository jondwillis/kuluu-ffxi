//! Counts the particle pipeline variants that the shipped effect DATs can draw, and holds the
//! warm-up set of `ffxi_particle_material` to them.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::*;
use crate::ffxi_particle_material::{
    warm_pipeline_variants, warm_proxy_mesh, FfxiParticleMaterial, ParticlePipelineVariant,
};
use crate::scheduler_runtime::{parse_action_bytes, ActionAssets, GLOBAL_EFFECT_DIR_FILE_ID};
use ffxi_dat::DatRoot;

fn assets(root: &DatRoot, file_id: u32) -> Option<ActionAssets> {
    let location = root.resolve(file_id).ok()?;
    let bytes = std::fs::read(location.path_under(root)).ok()?;
    Some(parse_action_bytes(&bytes).1)
}

/// The variants every generator of `local` can draw, as the spawn path builds its materials.
fn variants_of(
    local: &ActionAssets,
    global: Option<&ActionAssets>,
    images: &mut Assets<Image>,
) -> BTreeSet<ParticlePipelineVariant> {
    let mut found = BTreeSet::new();
    for ((directory, _), def) in &local.particle_defs_by_dir {
        let Some((template, _, texture, path)) =
            resolve_routine_mesh(local, global, *directory, def, images)
        else {
            continue;
        };
        let normals = is_specular_element(def);
        let material = FfxiParticleMaterial::for_def(def, texture, 0, path);
        found.insert(ParticlePipelineVariant::of(&material, normals));
        for (index, part) in template.parts.iter().enumerate().skip(1) {
            let part = material.for_mmb_part(def, part.texture.clone(), index);
            found.insert(ParticlePipelineVariant::of(&part, normals));
        }
    }
    found
}

fn weapon_skill_files(root: &DatRoot) -> BTreeSet<u32> {
    let dll = ffxi_dat::main_dll::MainDll::load(root.root()).expect("FFXiMain.dll");
    let animations: BTreeSet<u16> = ffxi_vocab::action_anim::WEAPON_SKILL_ANIMATION
        .iter()
        .map(|&(_, animation)| animation)
        .collect();
    let mut files = BTreeSet::new();
    for race in 1..9 {
        for &animation in &animations {
            let (base, offset) = match animation.checked_sub(0x100) {
                Some(high) => (dll.base_high_weapon_skill_index(race), high),
                None => (dll.base_weapon_skill_index(race), animation),
            };
            if let Some(base) = base {
                files.insert(u32::from(base) + u32::from(offset));
            }
        }
    }
    files
}

#[test]
fn the_warm_set_covers_every_variant_the_effect_dats_draw() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    use ffxi_vocab::action_anim as anim;
    let global = assets(&root, GLOBAL_EFFECT_DIR_FILE_ID).expect("global effect DAT");
    let groups: [(&str, BTreeSet<u32>); 6] = [
        ("global", [GLOBAL_EFFECT_DIR_FILE_ID].into()),
        (
            "spells",
            (1..1024)
                .filter_map(|id| anim::spell_file_id(id, None))
                .collect(),
        ),
        (
            "abilities",
            (0..2048)
                .filter_map(|id| anim::ability_file_id(id, None))
                .collect(),
        ),
        ("weapon skills", weapon_skill_files(&root)),
        (
            "mob skills",
            anim::MOB_SKILL_ANIMATION
                .iter()
                .map(|&(_, a)| anim::mob_skill_file_id(a))
                .collect(),
        ),
        (
            "zones",
            (0..600)
                .filter_map(ffxi_dat::zone_dat::zone_id_to_mzb_file_id)
                .collect(),
        ),
    ];
    let mut images = Assets::<Image>::default();
    let mut all = BTreeSet::new();
    for (name, files) in groups {
        let per_file: Vec<BTreeSet<ParticlePipelineVariant>> = files
            .iter()
            .filter_map(|&id| assets(&root, id))
            .map(|local| variants_of(&local, Some(&global), &mut images))
            .filter(|set| !set.is_empty())
            .collect();
        let mut users: HashMap<ParticlePipelineVariant, usize> = HashMap::new();
        for set in &per_file {
            for &v in set {
                *users.entry(v).or_default() += 1;
            }
        }
        let mut ranked: Vec<_> = users.into_iter().collect();
        ranked.sort_by_key(|&(v, n)| (std::cmp::Reverse(n), v));
        let mut taken = BTreeSet::new();
        let mut needed = BTreeMap::new();
        for (count, &(v, _)) in ranked.iter().enumerate() {
            taken.insert(v);
            let covered = per_file.iter().filter(|set| set.is_subset(&taken)).count();
            for percent in [90, 99, 100] {
                if covered * 100 >= per_file.len() * percent {
                    needed.entry(percent).or_insert(count + 1);
                }
            }
        }
        println!(
            "{name}: {} effect files, {} variants, to cover 90/99/100%: {needed:?}",
            per_file.len(),
            ranked.len()
        );
        for (v, n) in &ranked {
            println!("  {n:6} {v:?}");
        }
        all.extend(ranked.iter().map(|&(v, _)| v));
    }
    println!("all groups: {} variants", all.len());
    let warmed = warm_pipeline_variants();
    let missing: Vec<_> = all.difference(&warmed).collect();
    assert!(missing.is_empty(), "not warmed: {missing:#?}");
    assert!(!all.is_empty(), "the DAT walk found no variant");
}

#[test]
fn a_warm_proxy_mesh_has_the_layout_of_an_element_mesh() {
    let attributes = |mesh: &Mesh| -> Vec<_> { mesh.attributes().map(|(a, _)| a.id).collect() };
    let element = empty_mesh();
    let plain = warm_proxy_mesh(false);
    assert_eq!(attributes(&plain), attributes(&element));
    assert_eq!(plain.primitive_topology(), element.primitive_topology());
    let mut specular = element;
    specular.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32; 3]; 4]);
    assert_eq!(attributes(&warm_proxy_mesh(true)), attributes(&specular));
}
