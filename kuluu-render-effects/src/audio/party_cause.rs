use super::bgm_switch::BattleCause;

/// What a party-claimed mob inside the music radius counts as.
///
/// Only a mob seen unclaimed on the previous frame and claimed now is a new engage. A mob that
/// arrives already claimed, as one does when it returns to the entity list, is a return. A mob
/// that stays claimed and comes inside the radius is a crossing.
pub(super) fn cause_for(
    claimed_near: &[u32],
    prev_claimed: &[u32],
    prev_unclaimed: &[u32],
) -> BattleCause {
    let new_claimed = || claimed_near.iter().filter(|id| !prev_claimed.contains(id));
    if new_claimed().any(|id| prev_unclaimed.contains(id)) {
        BattleCause::PartyEngage
    } else if new_claimed().next().is_some() {
        BattleCause::PartyReturn
    } else {
        BattleCause::PartyCrossing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mob_claimed_after_an_unclaimed_sighting_is_an_engage() {
        assert_eq!(cause_for(&[7], &[], &[7]), BattleCause::PartyEngage);
    }

    #[test]
    fn a_mob_that_arrives_already_claimed_is_a_return() {
        assert_eq!(cause_for(&[7], &[], &[]), BattleCause::PartyReturn);
    }

    #[test]
    fn a_mob_claimed_on_the_previous_frame_is_a_crossing() {
        assert_eq!(cause_for(&[7], &[7], &[]), BattleCause::PartyCrossing);
    }
}
