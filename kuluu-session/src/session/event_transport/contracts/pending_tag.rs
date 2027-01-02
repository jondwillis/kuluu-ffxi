use super::*;

/// Both cancel drives wait and send no EVENT_END.
fn assert_cancel_ignored(host: &mut Host) {
    for drive in [Drive::Cancel, Drive::BackCancel] {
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
    assert!(host.dialog.has_pending_tag());
    assert_cancel_ignored(&mut host);
    assert!(host.dialog.has_pending_tag());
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

/// The World cancel-input path (Escape after the dialog frame is gone) waits
/// for the pending tag too, and cancels normally after the ack.
#[tokio::test]
async fn cancel_input_waits_for_the_pending_tag() {
    const OP_TAG: u8 = 0x43;
    let program = vec![OP_TAG, 0, OP_TAG, 1, 0x26];
    let mut host = Host::new(
        EventDat {
            blocks: vec![block(program, vec![0])],
        },
        FARE,
    )
    .await;
    assert!(host.dialog.has_pending_tag());
    assert!(
        host.dialog.press_cancel_input(),
        "the event takes the press"
    );
    for _ in 0..4 {
        let step = host.step(Drive::Tick(0.0));
        assert!(matches!(step.advance, Advance::Waiting));
        assert!(step.completion.is_none());
        assert!(packets(&step)
            .iter()
            .all(|p| p.opcode != map::c2s::EVENT_END));
    }
    assert!(host.dialog.active_end().is_some());
    assert!(host.dialog.has_pending_tag());
    let body = map::event_position_wire::EVENT_RECV_PENDING.to_le_bytes();
    let release = framing::SubPacket {
        opcode: map::s2c::EVENTUCOFF,
        sequence: 0,
        data: &body,
    };
    assert!(server_ack_matches(&mut host.dialog, &release));
    assert!(matches!(
        host.step(Drive::ServerAck).advance,
        Advance::Waiting
    ));
    assert!(host.dialog.active_end().is_some());
    assert!(host.dialog.press_cancel_input());
    let mut ended = false;
    for _ in 0..3 {
        if let Advance::Ended { end_para, .. } = host.step(Drive::Tick(0.0)).advance {
            assert_eq!(end_para, ffxi_event::EVENT_CANCELLED_END_PARA);
            ended = true;
            break;
        }
    }
    assert!(ended, "Escape cancels after the ack");
}

/// A reply poll has no pending tag. Escape leaves it held, and the late reply
/// resumes the event.
async fn assert_cancel_waits_for_the_reply(
    mut program: Vec<u8>,
    reply: impl FnOnce(&mut crate::event_dialog::EventDialogSession),
) {
    const RESUME_TICKS: usize = 4;
    message(&mut program, 0);
    program.push(OP_EXECEND);
    let mut host = Host::new(
        EventDat {
            blocks: vec![block(program, vec![0])],
        },
        FARE,
    )
    .await;
    assert!(!host.dialog.has_pending_tag());
    assert_cancel_ignored(&mut host);
    assert!(host.dialog.press_cancel_input());
    for _ in 0..RESUME_TICKS {
        assert!(matches!(
            host.step(Drive::Tick(0.0)).advance,
            Advance::Waiting
        ));
    }
    assert!(host.dialog.active_end().is_some());
    reply(&mut host.dialog);
    let mut shown = false;
    for _ in 0..RESUME_TICKS {
        shown = shown || matches!(host.step(Drive::Tick(0.0)).advance, Advance::Frame(_));
    }
    assert!(shown, "the late reply resumes the dialog");
}

/// The late reply is s2c 0x059.
#[tokio::test]
async fn cancel_waits_for_the_world_pass_reply() {
    const OP_FRIENDPASS: u8 = 0x87;
    assert_cancel_waits_for_the_reply(vec![OP_FRIENDPASS, 0, OP_FRIENDPASS, 1], |dialog| {
        dialog.apply_world_pass_reply(&ffxi_event::WorldPassReply::default());
    })
    .await;
}

/// The late reply is s2c 0x031.
#[tokio::test]
async fn cancel_waits_for_the_recipe_reply() {
    const OP_RECIPE: u8 = 0x8C;
    let mut program = vec![OP_RECIPE, 0];
    program.extend([0; 6]);
    program.extend([OP_RECIPE, 1]);
    assert_cancel_waits_for_the_reply(program, |dialog| {
        dialog.apply_recipe_reply(&ffxi_event::RecipeReply::default());
    })
    .await;
}
