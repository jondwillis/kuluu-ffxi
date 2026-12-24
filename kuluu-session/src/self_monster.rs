//! The snapshot record of the own monster, from the s2c 0x063 monster blocks.

/// The species level comes from the type 3 block for species below 128 and
/// from the type 4 block above it.
pub(crate) fn self_monster(
    monstrosity: &ffxi_proto::monstrosity::MonstrosityState,
) -> Option<kuluu_snapshot::SelfMonster> {
    let profile = monstrosity.profile.as_ref()?;
    let species = usize::from(profile.species);
    let level = match species.checked_sub(profile.levels.len()) {
        None => profile.levels.get(species),
        Some(above) => monstrosity
            .levels
            .as_ref()
            .and_then(|l| l.levels.get(above)),
    };
    Some(kuluu_snapshot::SelfMonster {
        species: profile.species,
        level: level.copied().unwrap_or(0),
        rank: profile.rank,
        infamy: profile.infamy,
    })
}
