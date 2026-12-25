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
        name_tokens: monstrosity.name_tokens,
        party_name: monstrosity
            .party_name
            .map(|name| kuluu_snapshot::MonsterPartyName {
                species: name.species,
                words: name.words,
            }),
    })
}

pub(crate) fn monster_roster(
    monstrosity: &ffxi_proto::monstrosity::MonstrosityState,
) -> Option<kuluu_snapshot::MonsterRoster> {
    let record = monstrosity.main()?;
    let profile = monstrosity.profile.as_ref()?;
    let mut levels = profile.levels.clone();
    let mut variants = Vec::new();
    let mut special_instincts = Vec::new();
    if let Some(block) = monstrosity.levels.as_ref() {
        levels.extend_from_slice(&block.levels);
        variants = block.variant_ownership.clone();
        special_instincts = block.instinct_bits.clone();
    }
    Some(kuluu_snapshot::MonsterRoster {
        sub: record.sub,
        tier: record.tier,
        species: profile.species,
        levels,
        variants,
        instincts: record.instincts,
        instinct_tiers: profile.instinct_ownership.clone(),
        special_instincts,
    })
}
