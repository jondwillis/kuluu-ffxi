//! Installed-resource guards for native fishing pose selection.
//!
//! Historical policy source: research/xim Actor.kt `updateFishingState`.
//! The native selector uses `fsh0`..`fsh6` routine names; these tests locate their
//! Motion stages and referenced clips in the selected install.
//! Asset presence does not establish original-client dispatch, looping, or timing;
//! `docs/fishing-contract-audit.json` (`fishing.pose-phases`) maps the paired evidence.
//! Real-DAT acceptance requires the printed install and overlay provenance.

use ffxi_dat::main_dll::{MainDll, ACTION_ANIM_FISHING_OFFSET, ACTION_ANIM_MOUNT_OFFSET};
use ffxi_dat::resource_dir::ResourceDir;
use ffxi_dat::DatRoot;
use kuluu_render::look_resolver::PC_LOOK_RACES;

/// The macro-state phases `ffxi_actor::fishing_clip` maps: cast/wait, fighting,
/// then the five resolutions.
const PHASES: [u8; 7] = [0, 1, 2, 3, 4, 5, 6];

/// The offsets past the action-animation base the fishing and mount DATs are
/// searched among; both lie well inside it.
const ACTION_ANIM_PROBE_OFFSETS: std::ops::Range<u16> = 0..8;

fn install() -> Option<DatRoot> {
    ffxi_dat::archive::open_test_install()
}

fn fishing_dir(root: &DatRoot, race: u8) -> Option<ResourceDir> {
    let dll = MainDll::load(root.root()).ok()?;
    let base = dll.base_action_animation_index(race)?;
    let loc = root
        .resolve(u32::from(base + ACTION_ANIM_FISHING_OFFSET))
        .ok()?;
    let bytes = std::fs::read(loc.path_under(root)).ok()?;
    Some(ResourceDir::from_bytes(bytes))
}

/// Each race's fishing DAT must carry a routine for every phase, and each of
/// those must name a Motion clip that is present in the same DAT. A break
/// anywhere in that chain is a silently missing pose.
#[test]
fn every_race_resolves_every_fishing_phase_to_a_real_clip() {
    let Some(root) = install() else {
        eprintln!("no FFXI install; skipping");
        return;
    };

    for race in PC_LOOK_RACES {
        let Some(dir) = fishing_dir(&root, race) else {
            panic!("race {race}: no fishing DAT at action base + {ACTION_ANIM_FISHING_OFFSET}");
        };
        let routines = dir.collect_schedulers();
        let clips: Vec<String> = dir
            .collect_animations()
            .iter()
            .map(|a| a.id.as_str().to_string())
            .collect();

        for phase in PHASES {
            let fc = ffxi_actor::actor_state::fishing_clip(phase)
                .unwrap_or_else(|| panic!("phase {phase} has no clip mapping"));
            let want = fc.id.as_str();

            let routine = routines
                .iter()
                .find(|s| String::from_utf8_lossy(&s.name).trim_end() == want)
                .unwrap_or_else(|| panic!("race {race}: no `{want}` routine in the fishing DAT"));

            let motion = routine
                .stages
                .iter()
                .find(|t| t.stage.kind == ffxi_dat::scheduler::StageKind::Motion)
                .unwrap_or_else(|| panic!("race {race} `{want}`: routine has no Motion stage"));
            let motion_id = String::from_utf8_lossy(&motion.stage.id)
                .trim_end()
                .to_string();

            // Retail clip ids end in a `?` wildcard standing for the slot digit,
            // so the concrete animations are `<stem>0`, `<stem>1`, …
            let stem = motion_id.trim_end_matches('?');
            assert!(
                clips.iter().any(|c| c.starts_with(stem)),
                "race {race} `{want}` -> Motion `{motion_id}`, but no clip starts with `{stem}`; \
                 have {clips:?}"
            );
        }
    }
}

/// The fight and nudge routines read their clips from the DAT: `fsh7`, `fsh8` and `fsh9` loop
/// `fhb?`, `fhc?` and `fhd?`, and each stops the other fight routines.
#[test]
fn every_race_maps_fsh7_to_fsh9_to_fhb_fhc_fhd_and_they_stop_each_other() {
    let Some(root) = install() else { return };
    let want = [("fsh7", "fhb?"), ("fsh8", "fhc?"), ("fsh9", "fhd?")];
    for race in PC_LOOK_RACES {
        let Some(dir) = fishing_dir(&root, race) else {
            panic!("race {race}: no fishing DAT")
        };
        let routines = dir.collect_schedulers();
        let clips: Vec<String> = dir
            .collect_animations()
            .iter()
            .map(|a| a.id.as_str().to_string())
            .collect();
        for (routine, clip) in want {
            let r = routines
                .iter()
                .find(|s| String::from_utf8_lossy(&s.name).trim_end() == routine)
                .unwrap_or_else(|| panic!("race {race}: no `{routine}`"));
            let motion = r
                .stages
                .iter()
                .find(|t| t.stage.kind == ffxi_dat::scheduler::StageKind::Motion)
                .unwrap_or_else(|| panic!("race {race} `{routine}`: no Motion stage"));
            assert_eq!(String::from_utf8_lossy(&motion.stage.id), clip, "{routine}");
            assert!(
                // The count differs per race (84 to 106 observed), so only a long loop is asserted.
                motion.stage.max_loops >= 50,
                "race {race} {routine} loops {}",
                motion.stage.max_loops
            );
            assert!(
                clips
                    .iter()
                    .any(|c| c.starts_with(clip.trim_end_matches('?'))),
                "race {race}: no clip {clip} in {clips:?}"
            );
            let stops: Vec<String> = r
                .stages
                .iter()
                .filter(|t| t.stage.kind == ffxi_dat::scheduler::StageKind::StopRoutine)
                .map(|t| String::from_utf8_lossy(&t.stage.id).to_string())
                .collect();
            for (other, _) in want.iter().filter(|(o, _)| *o != routine) {
                assert!(
                    stops.iter().any(|s| s == other),
                    "`{routine}` stops {other}"
                );
            }
        }
    }
}

/// The sweat routines s2c 0x038 SCHEDULOR names during a fight ride in the same
/// DAT, so loading it is what makes that packet actionable too (kuluu-t5ru).
#[test]
fn the_fishing_dat_also_carries_the_sweat_routines() {
    let Some(root) = install() else { return };
    let Some(dir) = fishing_dir(&root, 1) else {
        panic!("race 1: no fishing DAT")
    };
    let names: Vec<String> = dir
        .collect_schedulers()
        .iter()
        .map(|s| String::from_utf8_lossy(&s.name).trim_end().to_string())
        .collect();
    for want in ["hits", "hitl"] {
        assert!(
            names.contains(&want.to_string()),
            "no `{want}` in {names:?}"
        );
    }
}

/// The offset is a measurement, not a guess: no other DAT near the action base
/// carries `fsh*`, so a wrong offset would silently load a DAT with no poses
/// rather than fail.
#[test]
fn the_fishing_offset_is_the_only_one_that_carries_fsh_routines() {
    let Some(root) = install() else { return };
    let Ok(dll) = MainDll::load(root.root()) else {
        return;
    };
    let Some(base) = dll.base_action_animation_index(1) else {
        return;
    };

    let carries_fsh = |offset: u16| -> bool {
        let Ok(loc) = root.resolve(u32::from(base + offset)) else {
            return false;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            return false;
        };
        ResourceDir::from_bytes(bytes)
            .collect_schedulers()
            .iter()
            .any(|s| String::from_utf8_lossy(&s.name).starts_with("fsh"))
    };

    assert!(carries_fsh(ACTION_ANIM_FISHING_OFFSET));
    let others: Vec<u16> = ACTION_ANIM_PROBE_OFFSETS
        .filter(|o| *o != ACTION_ANIM_FISHING_OFFSET && carries_fsh(*o))
        .collect();
    // +2 is the rod model's own copy of fsh0..fsh6; it poses the rod, not the
    // angler, so the actor must not pick it up by mistake.
    assert_eq!(
        others,
        vec![ACTION_ANIM_FISHING_OFFSET + 1],
        "unexpected DATs carrying fsh* near the action base"
    );
}

/// The AnimMo2 clip ids of one DAT off the race's action-animation base.
fn action_anim_clips(root: &DatRoot, dll: &MainDll, race: u8, offset: u16) -> Vec<String> {
    let Some(base) = dll.base_action_animation_index(race) else {
        return Vec::new();
    };
    let Ok(loc) = root.resolve(u32::from(base + offset)) else {
        return Vec::new();
    };
    let Ok(bytes) = std::fs::read(loc.path_under(root)) else {
        return Vec::new();
    };
    ResourceDir::from_bytes(bytes)
        .collect_animations()
        .iter()
        .map(|a| a.id.as_str().to_string())
        .collect()
}

/// The mount DAT is the one at `ACTION_ANIM_MOUNT_OFFSET` for every race: it
/// carries the chocobo seat (`chi?`) and the other mounts' seat (`1un?`), and
/// no other DAT near the base carries `1un?` -- so a wrong offset would leave
/// a rider standing on the saddle rather than fail.
#[test]
fn the_mount_offset_carries_both_seat_families_and_is_the_only_one_with_1un() {
    let Some(root) = install() else { return };
    let Ok(dll) = MainDll::load(root.root()) else {
        return;
    };
    const CHOCOBO_SEAT: &str = "chi";
    const OTHER_MOUNT_SEAT: &str = "1un";
    let has = |clips: &[String], stem: &str| clips.iter().any(|c| c.starts_with(stem));

    for race in PC_LOOK_RACES {
        let mount = action_anim_clips(&root, &dll, race, ACTION_ANIM_MOUNT_OFFSET);
        assert!(
            has(&mount, CHOCOBO_SEAT),
            "race {race}: no `{CHOCOBO_SEAT}?` clip at action base + {ACTION_ANIM_MOUNT_OFFSET}; have {mount:?}"
        );
        assert!(
            has(&mount, OTHER_MOUNT_SEAT),
            "race {race}: no `{OTHER_MOUNT_SEAT}?` clip at action base + {ACTION_ANIM_MOUNT_OFFSET}; have {mount:?}"
        );
        let others: Vec<u16> = ACTION_ANIM_PROBE_OFFSETS
            .filter(|o| {
                *o != ACTION_ANIM_MOUNT_OFFSET
                    && has(&action_anim_clips(&root, &dll, race, *o), OTHER_MOUNT_SEAT)
            })
            .collect();
        assert!(
            others.is_empty(),
            "race {race}: `{OTHER_MOUNT_SEAT}?` also at offsets {others:?}"
        );
    }
}
