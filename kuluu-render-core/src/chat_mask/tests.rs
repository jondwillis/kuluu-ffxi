use std::sync::Arc;

use ffxi_dat::word_mask::test_support::dictionary_file;
use ffxi_dat::word_mask::WordMask;
use kuluu_snapshot::{ChatChannel, ChatLine};

use super::*;
use crate::snapshot::SceneState;

fn mask() -> Arc<WordMask> {
    Arc::new(WordMask::from_encrypted(&dictionary_file(&["zorp"], &[])).unwrap())
}

fn line(channel: ChatChannel, sender: &str, text: &str) -> ChatLine {
    ChatLine {
        channel,
        sender: sender.into(),
        text: text.into(),
        ..Default::default()
    }
}

fn admit(state: &mut SceneState) {
    state.admit_server_chat(&Default::default(), Default::default());
}

#[test]
fn chat_bodies_and_server_lines_are_masked_and_the_sender_kept() {
    let mask = mask();
    for channel in [
        ChatChannel::Say,
        ChatChannel::Shout,
        ChatChannel::Yell,
        ChatChannel::Tell,
        ChatChannel::Party,
        ChatChannel::Linkshell2,
    ] {
        let masked = masked_line(&mask, &line(channel, "Zorp", "a zorp")).unwrap();
        assert_eq!(
            (masked.sender.as_str(), masked.text.as_str()),
            ("Zorp", "a ????")
        );
        assert_eq!(
            masked_line(&mask, &line(channel, "", "zorp 13"))
                .unwrap()
                .text,
            "???? 13"
        );
    }
}

#[test]
fn system_table_and_canned_emote_lines_stay() {
    let mask = mask();
    for channel in [
        ChatChannel::Other,
        ChatChannel::System,
        ChatChannel::GameMessage {
            log_mode: Some(121),
        },
        ChatChannel::Emote,
    ] {
        assert!(masked_line(&mask, &line(channel, "", "zorp")).is_none());
    }
}

#[test]
fn switching_the_filter_changes_only_later_lines() {
    let mut state = SceneState::default();
    state.snapshot.chat = vec![line(ChatChannel::Say, "Aa", "zorp one")].into();
    admit(&mut state);
    let first = state.snapshot.chat.clone();
    assert_eq!(first[0].text, "zorp one");

    state.chat_word_mask = ChatWordMask(Some(mask()));
    let second = line(ChatChannel::Say, "Aa", "zorp two");
    state.snapshot.chat = vec![line(ChatChannel::Say, "Aa", "zorp one"), second.clone()].into();
    admit(&mut state);
    assert_eq!(state.snapshot.chat[0].text, "zorp one");
    assert_eq!(state.snapshot.chat[1].text, "???? two");

    // The next snapshot carries the raw text again.
    state.chat_word_mask = ChatWordMask(None);
    state.snapshot.chat = vec![line(ChatChannel::Say, "Aa", "zorp one"), second].into();
    admit(&mut state);
    assert_eq!(state.snapshot.chat[0].text, "zorp one");
    assert_eq!(state.snapshot.chat[1].text, "???? two");
}
