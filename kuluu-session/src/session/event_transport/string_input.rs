use super::contracts::{block, packets, Host, FARE, INDEX, NPC, OP_EXECEND, TICK};
use super::*;
use crate::state::AgentEvent;
use ffxi_dat::event_dat::EventDat;
use ffxi_proto::map;

/// `71 00` opens a 16-byte string window, `71 01` sends the reply as c2s 0x060
/// PASSWARDS, and `71 02` waits for s2c 0x052 case 3 (CancelInput).
pub(super) async fn string_input_contract() {
    let program = vec![0x71, 0x00, 0x71, 0x01, 0x71, 0x02, OP_EXECEND];
    for reply in ["Surveytwon", ""] {
        let dat = EventDat {
            blocks: vec![block(program.clone(), vec![])],
        };
        let mut host = Host::new(dat, FARE).await;
        let frame = std::iter::from_fn(|| host.receiver.try_recv().ok())
            .find_map(|event| match event {
                AgentEvent::EventDialog { dialog } => Some(dialog),
                _ => None,
            })
            .expect("the string request publishes a frame");
        assert!(frame.text_entry && frame.choices.is_empty());
        assert_eq!(frame.prompt.as_deref(), Some("Password:"));
        assert!(host.dialog.text_input_target().is_some());

        let held = host.step(Drive::Tick(TICK));
        assert!(matches!(held.advance, Advance::Waiting));
        assert!(host.dialog.text_input_target().is_some());

        let answered = host.step(Drive::Text(reply.into()));
        assert!(matches!(answered.advance, Advance::Waiting));
        assert!(host.dialog.text_input_target().is_none());
        assert!(
            host.dialog.take_frame_closed(),
            "the answer closes the input bar"
        );
        let sent = packets(&answered);
        let pass = sent
            .iter()
            .find(|packet| packet.opcode == map::c2s::PASSWARDS)
            .expect("the reply sends PASSWARDS");
        assert_eq!(pass.data.len(), 24);
        assert_eq!(&pass.data[0..4], &NPC.to_le_bytes(), "UniqueNo");
        assert_eq!(&pass.data[4..6], &INDEX.to_le_bytes(), "ActIndex");
        assert_eq!(&pass.data[6..8], &[0, 0], "padding");
        let mut expected = [0u8; 16];
        expected[..reply.len()].copy_from_slice(reply.as_bytes());
        assert_eq!(&pass.data[8..24], &expected, "String[16]");
        assert!(sent.iter().all(|p| p.opcode != map::c2s::EVENT_END));

        // The server wait holds until 0x052 case 3 clears it.
        let waited = host.step(Drive::Tick(TICK));
        assert!(matches!(waited.advance, Advance::Waiting));
        assert!(packets(&waited).is_empty());
        assert!(host.dialog.active_end().is_some());

        host.packet(map::s2c::EVENTUCOFF, &3u32.to_le_bytes());
        let mut ended = false;
        for _ in 0..4 {
            let step = host.step(Drive::Tick(TICK));
            if matches!(
                step.advance,
                Advance::Ended {
                    end_para: 0,
                    error: None,
                    ..
                }
            ) {
                ended = true;
                break;
            }
            assert!(matches!(step.advance, Advance::Waiting));
        }
        assert!(ended, "CancelInput releases 0x71 case 0x02 to the end");
    }
}
