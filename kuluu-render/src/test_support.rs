//! Fixture ids shared by the unit tests of this crate.

/// Local player actor id in the audio, nameplate, actor-look and scheduler fixtures.
pub(crate) const SELF_ID: u32 = 0x0100_0001;

/// Curilla, event 503's party lead, in the scheduler actor-cue fixtures.
pub(crate) const NPC: u32 = 0x010E_60D5;

/// Bytes of zone DAT `file_id` from the test install, or `None` when no install is present.
pub(crate) fn zone_dat(file_id: u32) -> Option<Vec<u8>> {
    let root = ffxi_dat::archive::open_test_install()?;
    let loc = root.resolve(file_id).ok()?;
    std::fs::read(loc.path_under(&root)).ok()
}
