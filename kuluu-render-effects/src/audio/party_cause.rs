use super::bgm_switch::BattleCause;

/// What a party-claimed mob inside the music radius counts as.
///
/// Only a mob seen unclaimed on the previous frame and claimed now is a new engage. A mob that
/// arrives already claimed, such as one that returns after leaving the entity list, is a
/// crossing.
pub(super) fn cause_for(
    claimed_near: &[u32],
    prev_claimed: &[u32],
    prev_unclaimed: &[u32],
) -> BattleCause {
    let engaged_now = claimed_near
        .iter()
        .any(|id| !prev_claimed.contains(id) && prev_unclaimed.contains(id));
    if engaged_now {
        BattleCause::PartyEngage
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
    fn a_mob_that_arrives_already_claimed_is_a_crossing() {
        assert_eq!(cause_for(&[7], &[], &[]), BattleCause::PartyCrossing);
    }

    #[test]
    fn a_mob_claimed_on_the_previous_frame_is_a_crossing() {
        assert_eq!(cause_for(&[7], &[7], &[]), BattleCause::PartyCrossing);
    }
}
