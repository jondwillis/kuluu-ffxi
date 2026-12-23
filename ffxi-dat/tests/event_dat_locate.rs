//! Pins [`event_dat_file_id`] against a real install: the ids it computes must
//! resolve, through the install's own VTABLE/FTABLE, to the event DATs a
//! hand-materialised zone -> ROM-path table names. Self-skips without an
//! install.

use std::path::{Path, PathBuf};

use ffxi_dat::archive::{open_test_install, DatRoot};
use ffxi_dat::event_dat::EventDat;
use ffxi_dat::event_locate::{event_dat_file_id, event_dat_zones, EVENT_DAT_ZONE_ID_MAX};

/// The one zone id inside `0..=EVENT_DAT_ZONE_ID_MAX` that VTABLE marks missing
/// on both installs, so it has no event DAT to resolve.
const EVENT_ZONE_ID_ABSENT: u16 = 286;

/// `(zone_id, install-relative DAT path)` carried over from the retired table,
/// spanning both offsets and both ends of the zone-id space.
const PINNED_PATHS: &[(u16, &str)] = &[
    (0, "ROM3/0/66.DAT"),
    (230, "ROM/21/39.DAT"),
    (256, "ROM9/5/53.DAT"),
    (299, "ROM/378/101.DAT"),
];

fn install() -> Option<DatRoot> {
    let root = open_test_install();
    if root.is_none() {
        eprintln!("SKIP: no FFXI install");
    }
    root
}

fn relative_path(root: &DatRoot, zone: u16) -> PathBuf {
    root.resolve(event_dat_file_id(zone))
        .unwrap_or_else(|e| panic!("zone {zone} event DAT id does not resolve: {e}"))
        .join_under(Path::new(""))
}

#[test]
fn pinned_zones_resolve_to_the_paths_the_table_named() {
    let Some(root) = install() else { return };
    for &(zone, expected) in PINNED_PATHS {
        assert_eq!(
            relative_path(&root, zone),
            PathBuf::from(expected),
            "zone {zone} event DAT moved"
        );
    }
}

#[test]
fn every_event_zone_resolves_to_a_file_that_parses() {
    let Some(root) = install() else { return };
    let zones = event_dat_zones(&root);
    let unresolved: Vec<u16> = (0..=EVENT_DAT_ZONE_ID_MAX)
        .filter(|zone| !zones.contains(zone))
        .collect();
    let mut missing = Vec::new();
    let mut unparsed = Vec::new();

    for &zone in &zones {
        let loc = root
            .resolve(event_dat_file_id(zone))
            .expect("listed zone locates");
        let path = loc.path_under(&root);
        match std::fs::read(&path) {
            Ok(bytes) if EventDat::parse(&bytes).is_ok() => {}
            Ok(_) => unparsed.push(zone),
            Err(_) => missing.push((zone, path)),
        }
    }

    assert_eq!(
        unresolved,
        vec![EVENT_ZONE_ID_ABSENT],
        "event DAT ids that no longer resolve"
    );
    assert!(
        root.resolve(event_dat_file_id(EVENT_DAT_ZONE_ID_MAX + 1))
            .is_err(),
        "this install carries event DATs above EVENT_DAT_ZONE_ID_MAX"
    );
    assert!(
        missing.is_empty(),
        "event DATs resolved but absent: {missing:?}"
    );
    assert!(
        unparsed.is_empty(),
        "event DATs that do not parse: {unparsed:?}"
    );
}

/// The reference requested these actors, in this order, when the server
/// started Bastok Mines event 1 (docs/event-mines-opening-live-observations.json).
#[test]
fn bastok_mines_event_1_names_its_actors_in_file_order() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let loc = root
        .resolve(ffxi_dat::event_locate::event_dat_file_id(234))
        .expect("event DAT resolves");
    let bytes = std::fs::read(loc.path_under(&root)).expect("event DAT readable");
    let dat = ffxi_dat::event_dat::EventDat::parse(&bytes).expect("event DAT parses");
    let actors = dat.actors_with_event(1);
    assert_eq!(actors[0], ffxi_dat::event_dat::ZONE_PLAYER_ACTOR);
    let indices: Vec<u32> = actors[1..].iter().map(|actor| actor & 0xFFF).collect();
    assert_eq!(
        indices,
        [
            0x01, 0x02, 0x03, 0x04, 0x06, 0x08, 0x09, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10, 0x16,
            0x17, 0x13, 0x12, 0x1d, 0x22, 0x2e, 0x49
        ]
    );
}

/// The Mog House first-talk event (zone 230, event 30023) starts on the
/// Moogle at index 141, which the list includes. The reference requested the
/// player and then 142 to 145, the last a second Moogle that the event directs
/// (docs/event-mog-house-first-talk-observations.json).
#[test]
fn mog_house_first_talk_event_names_the_reference_actor_requests() {
    let Some(root) = install() else { return };
    let loc = root
        .resolve(ffxi_dat::event_locate::event_dat_file_id(230))
        .expect("event DAT resolves");
    let bytes = std::fs::read(loc.path_under(&root)).expect("event DAT readable");
    let dat = ffxi_dat::event_dat::EventDat::parse(&bytes).expect("event DAT parses");
    let actors = dat.actors_with_event(30023);
    assert_eq!(actors[0], ffxi_dat::event_dat::ZONE_PLAYER_ACTOR);
    let indices: Vec<u32> = actors[1..].iter().map(|actor| actor & 0xFFF).collect();
    assert_eq!(indices, [141, 142, 143, 144, 145]);
}

/// The Mog Garden result scene 2047 (zone 280) has 90 participants and always
/// ends on index 142 (docs/event-participant-load-gate-static-research-20261207.json).
#[test]
fn mog_garden_event_2047_has_ninety_participants_ending_at_142() {
    let Some(root) = install() else { return };
    // The HorizonXI zone 280 event DAT names 88 participants, not retail's 90.
    if !ffxi_dat::archive::is_retail_test_install(&root) {
        return;
    }
    let loc = root
        .resolve(ffxi_dat::event_locate::event_dat_file_id(280))
        .expect("event DAT resolves");
    let bytes = std::fs::read(loc.path_under(&root)).expect("event DAT readable");
    let dat = ffxi_dat::event_dat::EventDat::parse(&bytes).expect("event DAT parses");
    let actors = dat.actors_with_event(2047);
    assert_eq!(actors.len(), 90);
    assert_eq!(actors[0], ffxi_dat::event_dat::ZONE_PLAYER_ACTOR);
    assert_eq!(actors.last().map(|a| a & 0x3FF), Some(142));
}

/// Table ids above the zone ids: the shared tables and the instance tables, with
/// the file ids docs/ui-quad-zone-string-resolver-static-research-20261202.md lists.
#[test]
fn table_ids_from_1000_up_resolve_to_event_dats_that_parse() {
    const PINNED: &[(u16, u32)] = &[(1000, 57881), (1001, 57882), (2000, 67611), (2032, 67643)];
    for &(table, file_id) in PINNED {
        assert_eq!(event_dat_file_id(table), file_id, "table {table}");
    }
    let Some(root) = install() else { return };
    for &(table, file_id) in PINNED {
        let location = root
            .resolve(file_id)
            .unwrap_or_else(|e| panic!("table {table}: {e}"));
        let bytes = std::fs::read(location.path_under(&root)).expect("read event DAT");
        EventDat::parse(&bytes).unwrap_or_else(|e| panic!("table {table}: {e}"));
    }
}
