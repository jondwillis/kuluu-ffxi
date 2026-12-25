#[cfg(test)]
mod tests {
    use super::*;

    const RIDING: DigFacts = DigFacts {
        on_chocobo: true,
        chocobo_index: 0,
        ground_refused: false,
        s_zone: false,
    };

    #[test]
    fn a_mog_house_is_silent() {
        assert_eq!(dig_gate(true, RIDING), DigGate::Silent);
    }

    /// Engaged (status 1), the generic mount (status 85) and foot all lack a
    /// chocobo, and the reference prints nothing for any of them.
    #[test]
    fn anything_but_a_chocobo_is_silent() {
        use kuluu_snapshot::{Mount, SceneSnapshot};
        for (status, mount) in [
            (ffxi_proto::decode::animation::NONE, None),
            (ffxi_proto::decode::animation::ATTACK, None),
            (
                ffxi_proto::decode::animation::MOUNT,
                Some(Mount::Other { mount_id: 2 }),
            ),
        ] {
            let snapshot = SceneSnapshot {
                self_server_status: status,
                self_mount: mount,
                ..Default::default()
            };
            let facts = DigFacts::observe(&snapshot, true);
            assert_eq!(dig_gate(false, facts), DigGate::Silent, "status {status}");
        }
    }

    #[test]
    fn index_3_skips_the_floor_test() {
        for index in 0..8 {
            let facts = DigFacts {
                chocobo_index: index,
                ground_refused: true,
                ..RIDING
            };
            let want = if index == 3 {
                DigGate::Send
            } else {
                DigGate::Refused
            };
            assert_eq!(dig_gate(false, facts), want, "index {index}");
        }
    }

    #[test]
    fn the_s_zones_take_index_2_and_3_and_index_4_never_digs() {
        for (s_zone, index, want) in [
            (true, 0, DigGate::Refused),
            (true, 1, DigGate::Refused),
            (true, 2, DigGate::Send),
            (true, 3, DigGate::Send),
            (true, 4, DigGate::Refused),
            (true, 5, DigGate::Refused),
            (false, 0, DigGate::Send),
            (false, 4, DigGate::Refused),
        ] {
            let facts = DigFacts {
                chocobo_index: index,
                s_zone,
                ..RIDING
            };
            assert_eq!(
                dig_gate(false, facts),
                want,
                "s_zone {s_zone} index {index}"
            );
        }
    }

    #[test]
    fn the_facts_come_from_the_snapshot() {
        let snapshot = kuluu_snapshot::SceneSnapshot {
            zone_id: Some(80),
            self_mount: Some(kuluu_snapshot::Mount::Chocobo {
                colour: Default::default(),
            }),
            self_chocobo_index: 2,
            ..Default::default()
        };
        assert_eq!(
            DigFacts::observe(&snapshot, false),
            DigFacts {
                on_chocobo: true,
                chocobo_index: 2,
                ground_refused: false,
                s_zone: true,
            }
        );
    }
}
