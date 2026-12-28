//! Whether the player may `/jump`, shared by the typed command and the session
//! command path (docs/charts/slash-commands-jump-refused.md).

use ffxi_proto::decode::animation;

/// What the ruling reads about the own character.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JumpState {
    /// The server animation byte of the own character.
    pub status: u8,
    pub mounted: bool,
    pub fishing: bool,
    pub in_event: bool,
    pub charmed: bool,
    pub costume: bool,
}

/// A state the reference refuses with a line of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JumpRefusal {
    Unconscious,
    Mounted,
    Fishing,
    Event,
    Charmed,
    Healing,
    Sitting,
    Synthesis,
    Costume,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JumpRuling {
    Start,
    Refuse(JumpRefusal),
    /// Neither idle nor engaged, in a state with no line: nothing happens.
    Ignore,
}

/// The states are asked in the reference's order, so the first one that holds
/// names the line.
pub fn jump_ruling(state: JumpState) -> JumpRuling {
    use JumpRefusal as R;
    let status = state.status;
    let refusals = [
        (animation::is_defeated(status), R::Unconscious),
        (state.mounted || animation::is_mounted(status), R::Mounted),
        (
            state.fishing || animation::fishing_phase(status).is_some(),
            R::Fishing,
        ),
        (state.in_event || status == animation::EVENT, R::Event),
        (state.charmed, R::Charmed),
        (status == animation::HEALING, R::Healing),
        (
            status == animation::SIT || animation::chair_index(status).is_some(),
            R::Sitting,
        ),
        (status == animation::SYNTH, R::Synthesis),
        (state.costume, R::Costume),
    ];
    if let Some((_, refusal)) = refusals.into_iter().find(|(holds, _)| *holds) {
        return JumpRuling::Refuse(refusal);
    }
    if matches!(status, animation::NONE | animation::ATTACK) {
        JumpRuling::Start
    } else {
        JumpRuling::Ignore
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(status: u8) -> JumpState {
        JumpState {
            status,
            ..Default::default()
        }
    }

    #[test]
    fn only_an_idle_or_engaged_player_jumps() {
        assert_eq!(jump_ruling(at(animation::NONE)), JumpRuling::Start);
        assert_eq!(jump_ruling(at(animation::ATTACK)), JumpRuling::Start);
        assert_eq!(jump_ruling(at(animation::OPEN_DOOR)), JumpRuling::Ignore);
    }

    #[test]
    fn each_charted_state_is_refused_with_its_own_reason() {
        use JumpRefusal as R;
        let idle = JumpState::default();
        for (state, refusal) in [
            (at(animation::DEFEATED), R::Unconscious),
            (at(animation::DEATH), R::Unconscious),
            (at(animation::CHOCOBO), R::Mounted),
            (at(animation::MOUNT), R::Mounted),
            (
                JumpState {
                    mounted: true,
                    ..idle
                },
                R::Mounted,
            ),
            (
                JumpState {
                    fishing: true,
                    ..idle
                },
                R::Fishing,
            ),
            (
                JumpState {
                    in_event: true,
                    ..idle
                },
                R::Event,
            ),
            (at(animation::EVENT), R::Event),
            (
                JumpState {
                    charmed: true,
                    ..idle
                },
                R::Charmed,
            ),
            (at(animation::HEALING), R::Healing),
            (at(animation::SIT), R::Sitting),
            (at(animation::SITCHAIR_FIRST), R::Sitting),
            (at(animation::SYNTH), R::Synthesis),
            (
                JumpState {
                    costume: true,
                    ..idle
                },
                R::Costume,
            ),
        ] {
            assert_eq!(jump_ruling(state), JumpRuling::Refuse(refusal), "{state:?}");
        }
    }
}
