use super::*;

const HUME_M: u8 = 1;
const ELVAAN_M: u8 = 3;
const SLOT_MAIN: u8 = 6;
const SLOT_SUB: u8 = 7;
/// Bronze Dagger's model in both hands on the w74 trial (docs/dual-wield-offhand-paired-observations-20261217-w74.json).
const DAGGER_MODEL: u16 = 164;
/// The look's sub slot word for that dagger: slot 7 over model 164 (reference look 28836).
const DAGGER_SUB_WORD: u16 = 0x70A4;

fn load_with_dagger_sub(root: &DatRoot, race: u8) -> Option<LoadedActor> {
    let dll = main_dll_for_root(root.root())?;
    let main = crate::look_resolver::equipment_dat_id(&dll, SLOT_MAIN, DAGGER_MODEL, race)?;
    let sub = crate::look_resolver::equipment_dat_id(&dll, SLOT_SUB, DAGGER_MODEL, race)?;
    load_pc_with_sub_model(
        root,
        race,
        false,
        &[main, sub],
        None,
        Some(main),
        Some(sub),
        Some(DAGGER_SUB_WORD),
        None,
    )
    .ok()
}

/// A dagger sub dual-wields, and the model carries left swings that pose left-hand clips. The
/// reference plays `bti?` with clips `al?0` on this trial; a loss here leaves the round right-only.
#[test]
fn dagger_sub_dual_wields_and_carries_left_swings() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let dll = main_dll_for_root(root.root()).expect("FFXiMain.dll loads");
    for race in [HUME_M, ELVAAN_M] {
        assert!(
            pc_dual_wields(&root, Some(&dll), race, Some(DAGGER_SUB_WORD), Some(0)),
            "race {race}"
        );
        let loaded = load_with_dagger_sub(&root, race).expect("PC loads");
        let left_clips: Vec<String> = ["bti0", "bti1", "bti2", "bti3"]
            .into_iter()
            .filter_map(|limb| {
                routine_motion_clip(
                    &loaded.routines,
                    &loaded.rejected_routines,
                    DatId::from_str(limb),
                )
            })
            .map(|clip| clip.as_str())
            .collect();
        assert!(!left_clips.is_empty(), "race {race} has no bti? swing");
        assert!(
            left_clips.iter().all(|clip| clip.starts_with("al")),
            "race {race} left swings pose {left_clips:?}"
        );
    }
}
