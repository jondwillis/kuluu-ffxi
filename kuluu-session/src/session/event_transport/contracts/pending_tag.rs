use super::*;

/// One message and the end, with no pending tag.
pub(super) fn talk_dat() -> EventDat {
    let mut program = vec![];
    message(&mut program, 0);
    program.push(OP_EXECEND);
    EventDat {
        blocks: vec![block(program, vec![0])],
    }
}

/// Both cancel drives wait and send no EVENT_END while a tag is held.
pub(super) fn assert_cancel_held(host: &mut Host) {
    for drive in [Drive::Cancel, Drive::BackCancel] {
        assert!(host.dialog.has_pending_tag());
        let step = host.step(drive);
        assert!(matches!(step.advance, Advance::Waiting));
        assert!(step.completion.is_none());
        assert!(packets(&step)
            .iter()
            .all(|p| p.opcode != map::c2s::EVENT_END));
    }
    assert!(host.dialog.active_end().is_some());
}

#[tokio::test]
async fn cancel_waits_for_the_pending_tag() {
    const OP_TAG: u8 = 0x43;
    const RESUME_TICKS: usize = 4;
    let mut program = vec![OP_TAG, 0, OP_TAG, 1];
    message(&mut program, 0);
    program.push(OP_EXECEND);
    let mut host = Host::new(
        EventDat {
            blocks: vec![block(program, vec![0])],
        },
        FARE,
    )
    .await;
    assert_cancel_held(&mut host);
    let body = map::event_position_wire::EVENT_RECV_PENDING.to_le_bytes();
    let release = framing::SubPacket {
        opcode: map::s2c::EVENTUCOFF,
        sequence: 0,
        data: &body,
    };
    assert!(server_ack_matches(&mut host.dialog, &release));
    let mut shown = matches!(host.step(Drive::ServerAck).advance, Advance::Frame(_));
    for _ in 0..RESUME_TICKS {
        shown = shown || matches!(host.step(Drive::Tick(0.0)).advance, Advance::Frame(_));
    }
    assert!(shown, "the dialog resumes after the ack");
    assert!(host.dialog.active_end().is_some());
}
