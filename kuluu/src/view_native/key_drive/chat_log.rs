//! The `chat_log` read-only query: published chat lines tagged with the retail chat-log mode.
//!
//! `seq` is the line's absolute index in the session history (`chat_base_seq + i`). The query
//! returns lines with `seq >= since`, newest `limit` of them, oldest first. `last` is the newest
//! `seq` in the snapshot, null when it holds no line.
//!
//! `hidden` is true for a line the Chat Filters policy, Damage Display or the Term Filter keeps out
//! of the visible log. A driver reads it to check a filter row without a screenshot.
//!
//! `mode` is the retail log mode number, so a driver can pin lines such as modes 20 and 21. A game
//! message carries its mode. A chat channel maps to the mode the reference printed it under in
//! recorded trials. A channel with no recorded mode reads null instead of a guess.

use kuluu_snapshot::{ChatChannel, ChatLine, SceneSnapshot};

pub(super) const DEFAULT_LIMIT: usize = 50;
const MAX_LIMIT: usize = 500;

/// The retail chat-log mode of a line, or `None` where no trial has recorded it.
fn log_mode(line: &ChatLine) -> Option<u16> {
    match line.channel {
        ChatChannel::GameMessage { log_mode } => log_mode.map(u16::from),
        ChatChannel::Say => Some(9),
        ChatChannel::Shout => Some(10),
        ChatChannel::Yell => Some(3),
        ChatChannel::Tell => Some(12),
        ChatChannel::Party => Some(13),
        ChatChannel::Linkshell => Some(14),
        ChatChannel::Linkshell2 => Some(214),
        ChatChannel::Emote => Some(7),
        ChatChannel::Echo => Some(121),
        _ => None,
    }
}

pub(super) fn response(
    snapshot: Option<&SceneSnapshot>,
    hidden: Option<&std::collections::BTreeSet<u64>>,
    since: u64,
    limit: usize,
) -> serde_json::Value {
    let Some(snapshot) = snapshot else {
        return serde_json::json!({
            "query": "chat_log", "status": "scene_unavailable", "last": null, "lines": [],
        });
    };
    let base = snapshot.chat_base_seq;
    let numbered: Vec<(u64, &ChatLine)> = snapshot
        .chat
        .iter()
        .enumerate()
        .map(|(i, line)| (base + i as u64, line))
        .filter(|(seq, _)| *seq >= since)
        .collect();
    let skip = numbered.len().saturating_sub(limit.min(MAX_LIMIT));
    let lines: Vec<_> = numbered[skip..]
        .iter()
        .map(|(seq, line)| {
            let hidden = hidden.is_some_and(|set| set.contains(seq));
            serde_json::json!({"seq": seq, "mode": log_mode(line), "text": line.text, "hidden": hidden})
        })
        .collect();
    let last = (!snapshot.chat.is_empty()).then(|| base + snapshot.chat.len() as u64 - 1);
    serde_json::json!({"query": "chat_log", "status": "ok", "last": last, "lines": lines})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};

    fn line(channel: ChatChannel, text: &str) -> ChatLine {
        ChatLine {
            channel,
            text: text.into(),
            ..ChatLine::default()
        }
    }

    fn snapshot() -> SceneSnapshot {
        SceneSnapshot {
            chat_base_seq: 10,
            chat: vec![
                line(ChatChannel::Say, "hello"),
                line(ChatChannel::GameMessage { log_mode: Some(20) }, "You hit."),
                line(ChatChannel::GameMessage { log_mode: Some(21) }, "You miss."),
                line(ChatChannel::Linkshell2, "ls2"),
                line(ChatChannel::Unity, "unity"),
            ],
            ..SceneSnapshot::default()
        }
    }

    fn seqs(reading: &serde_json::Value) -> Vec<u64> {
        reading["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|line| line["seq"].as_u64().unwrap())
            .collect()
    }

    #[test]
    fn query_parses_since_and_limit() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"chat_log","since":4,"limit":2}"#),
            Some(KeyMsg::Query(StateQuery::ChatLog { since: 4, limit: 2 }))
        ));
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"chat_log"}"#),
            Some(KeyMsg::Query(StateQuery::ChatLog {
                since: 0,
                limit: DEFAULT_LIMIT
            }))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"chat_log","since":-1}"#).is_none());
        assert!(KeyMsg::from_json_line(r#"{"query":"world_input","since":1}"#).is_none());
    }

    #[test]
    fn missing_scene_is_reported() {
        let reading = response(None, None, 0, 50);
        assert_eq!(reading["status"], "scene_unavailable");
        assert!(reading["lines"].as_array().unwrap().is_empty());
    }

    #[test]
    fn lines_carry_seq_and_retail_mode() {
        let reading = response(Some(&snapshot()), None, 0, 50);
        assert_eq!(reading["status"], "ok");
        assert_eq!(reading["last"], 14);
        let lines = reading["lines"].as_array().unwrap();
        assert_eq!(lines.len(), 5);
        assert_eq!(
            lines[0],
            serde_json::json!({"seq": 10, "mode": 9, "text": "hello", "hidden": false})
        );
        assert_eq!(lines[1]["mode"], 20);
        assert_eq!(lines[2]["mode"], 21);
        assert_eq!(lines[3]["mode"], 214);
        assert!(lines[4]["mode"].is_null());
    }

    #[test]
    fn hidden_lines_are_flagged() {
        let hidden = std::collections::BTreeSet::from([11]);
        let reading = response(Some(&snapshot()), Some(&hidden), 0, 50);
        let flags: Vec<bool> = reading["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|line| line["hidden"].as_bool().unwrap())
            .collect();
        assert_eq!(flags, [false, true, false, false, false]);
    }

    #[test]
    fn since_and_limit_select_the_newest_lines() {
        let snapshot = snapshot();
        assert_eq!(seqs(&response(Some(&snapshot), None, 12, 50)), [12, 13, 14]);
        assert_eq!(seqs(&response(Some(&snapshot), None, 0, 2)), [13, 14]);
        let empty = response(Some(&SceneSnapshot::default()), None, 0, 50);
        assert!(empty["last"].is_null());
    }
}
