#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::codec;
    use std::time::{Duration, Instant};

    /// The reference sent one packet for gaps of 0.9 s or less and two for 1.1 s or more
    /// (docs/play-clip-sequences-reference-implement-084c-w345-20261225.json).
    #[test]
    fn a_packet_id_is_refused_for_one_second_after_it_was_accepted() {
        let start = Instant::now();
        for (gap_ms, admitted) in [
            (0, false),
            (300, false),
            (700, false),
            (1000, false),
            (1001, true),
            (1500, true),
        ] {
            let mut gate = RestSendGate::default();
            assert!(gate.admit(codec::CAMP, start));
            assert_eq!(
                gate.admit(codec::CAMP, start + Duration::from_millis(gap_ms)),
                admitted,
                "gap {gap_ms} ms"
            );
        }
    }

    #[test]
    fn a_refused_send_does_not_restart_the_interval() {
        let start = Instant::now();
        let mut gate = RestSendGate::default();
        assert!(gate.admit(codec::SIT, start));
        assert!(!gate.admit(codec::SIT, start + Duration::from_millis(800)));
        assert!(gate.admit(codec::SIT, start + Duration::from_millis(1100)));
    }

    #[test]
    fn each_packet_id_has_its_own_interval() {
        let start = Instant::now();
        let mut gate = RestSendGate::default();
        assert!(gate.admit(codec::CAMP, start));
        assert!(gate.admit(codec::SIT, start));
    }
}
