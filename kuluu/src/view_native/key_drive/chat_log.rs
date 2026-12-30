//! The `chat_log` read-only query: published chat lines tagged with the retail chat-log mode.
//!
//! `seq` is the line's absolute index in the session history (`chat_base_seq + i`). The query
//! returns lines with `seq >= since`, newest `limit` of them, oldest first. `last` is the newest
//! `seq` in the snapshot, null when it holds no line.
//!
//! `hidden` is true for a line the Chat Filters policy, Damage Display or the Term Filter keeps out
//! of the visible log. A driver reads it to check a filter row without a screenshot.
//! A battle-log entry held for its caster's damage callback is not listed where it arrived, so the
//! lines with `hidden` false are the drawn log, one for one. Its release prints a copy, which is
//! listed; its seq is after the lines that printed while it waited.
//!
//! `mode` is the retail log mode number, so a driver can pin lines such as modes 20 and 21. A game
//! message carries its mode. A chat channel maps to the mode the reference printed it under in
//! recorded trials. A channel with no recorded mode reads null instead of a guess.

use kuluu_snapshot::{ChatChannel, ChatLine, SceneSnapshot};

pub(super) const DEFAULT_LIMIT: usize = 50;
const MAX_LIMIT: usize = 500;

/// The retail chat-log mode of a line, or `None` where no trial has recorded it.
///
/// `own` marks a line the player sent, which the reference logs under a mode
/// other than the one it uses for the same channel received: say 1, tell 4,
/// party 5, linkshell 6 and Linkshell 2 213 (docs/chat-tell-ls2-retrial-survey-131d-w305-20261207.json,
/// kuluu-next-1yjl.50). An own line of a channel with no recorded mode reads null.
fn log_mode(line: &ChatLine, own: bool) -> Option<u16> {
    if own {
        match line.channel {
            ChatChannel::Say => return Some(1),
            ChatChannel::Tell => return Some(4),
            ChatChannel::Party => return Some(5),
            ChatChannel::Linkshell => return Some(6),
            ChatChannel::Linkshell2 => return Some(213),
            ChatChannel::GameMessage { .. } | ChatChannel::Echo => {}
            _ => return None,
        }
    }
    match line.channel {
        ChatChannel::GameMessage { log_mode } => log_mode.map(u16::from),
        ChatChannel::Say => Some(9),
        ChatChannel::Shout => Some(10),
        ChatChannel::Yell => Some(11),
        ChatChannel::Tell => Some(12),
        ChatChannel::Party => Some(13),
        ChatChannel::Linkshell => Some(14),
        ChatChannel::Linkshell2 => Some(214),
        ChatChannel::Emote => Some(7),
        ChatChannel::Echo => Some(206),
        ChatChannel::AssistJ => Some(220),
        ChatChannel::AssistE => Some(222),
        _ => None,
    }
}

/// The renderer-local toasts the chat panel interleaves with the session lines.
#[derive(Clone, Copy)]
pub(super) struct Toasts<'a> {
    pub lines: &'a [ChatLine],
    pub pushed: u64,
    /// Absolute history indices of the session lines the battle-log hold took.
    pub held: Option<&'a std::collections::BTreeSet<u64>>,
}

/// Session lines and toasts in panel order, each with its seq, hidden flag and
/// whether it is a local toast (a line the player sent or a client notice).
///
/// The order is the one `rendered_chat` draws. A toast takes the next seq after the line before it.
/// Dropped toasts keep their seq numbers retired, so a seq never names two lines.
fn merged<'a>(
    snapshot: &'a SceneSnapshot,
    hidden: Option<&std::collections::BTreeSet<u64>>,
    toasts: Toasts<'a>,
) -> Vec<(u64, &'a ChatLine, bool, bool)> {
    let base = snapshot.chat_base_seq + toasts.pushed.saturating_sub(toasts.lines.len() as u64);
    let session = &snapshot.chat;
    let (mut i, mut j) = (0usize, 0usize);
    let mut out = Vec::with_capacity(session.len() + toasts.lines.len());
    let mut position = 0u64;
    while i < session.len() || j < toasts.lines.len() {
        let take_session = j >= toasts.lines.len()
            || (i < session.len()
                && snapshot.chat_base_seq + (i as u64) < toasts.lines[j].local_seq);
        // A held line keeps its seq unlisted, so a seq never names two lines.
        let seq = base + position;
        position += 1;
        if take_session {
            let history = snapshot.chat_base_seq + i as u64;
            if !toasts.held.is_some_and(|set| set.contains(&history)) {
                let hide = hidden.is_some_and(|set| set.contains(&history));
                out.push((seq, &session[i], hide, false));
            }
            i += 1;
        } else {
            out.push((seq, &toasts.lines[j], false, true));
            j += 1;
        }
    }
    out
}

pub(super) fn response(
    snapshot: Option<&SceneSnapshot>,
    hidden: Option<&std::collections::BTreeSet<u64>>,
    toasts: Toasts<'_>,
    since: u64,
    limit: usize,
) -> serde_json::Value {
    let Some(snapshot) = snapshot else {
        return serde_json::json!({
            "query": "chat_log", "status": "scene_unavailable", "last": null, "lines": [],
        });
    };
    let all = merged(snapshot, hidden, toasts);
    let last = all.last().map(|(seq, ..)| *seq);
    let numbered: Vec<_> = all.into_iter().filter(|(seq, ..)| *seq >= since).collect();
    let skip = numbered.len().saturating_sub(limit.min(MAX_LIMIT));
    let lines: Vec<_> = numbered[skip..]
        .iter()
        .map(|(seq, line, hidden, own)| {
            let text = kuluu_render::hud::chat_panel::format_chat_line(
                line.channel,
                &line.sender,
                &line.text,
            );
            serde_json::json!({"seq": seq, "mode": log_mode(line, *own), "text": ffxi_proto::autotranslate::readable(&text), "hidden": hidden})
        })
        .collect();
    serde_json::json!({"query": "chat_log", "status": "ok", "last": last, "lines": lines})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};

    const NO_TOASTS: Toasts<'static> = Toasts {
        lines: &[],
        pushed: 0,
        held: None,
    };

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
            ]
            .into(),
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
        let reading = response(None, None, NO_TOASTS, 0, 50);
        assert_eq!(reading["status"], "scene_unavailable");
        assert!(reading["lines"].as_array().unwrap().is_empty());
    }

    #[test]
    fn lines_carry_seq_and_retail_mode() {
        let reading = response(Some(&snapshot()), None, NO_TOASTS, 0, 50);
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
        let reading = response(Some(&snapshot()), Some(&hidden), NO_TOASTS, 0, 50);
        let flags: Vec<bool> = reading["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|line| line["hidden"].as_bool().unwrap())
            .collect();
        assert_eq!(flags, [false, true, false, false, false]);
    }

    #[test]
    fn a_released_battle_line_is_listed_once_and_two_like_hits_twice() {
        let hit = || line(ChatChannel::GameMessage { log_mode: Some(20) }, "You hit.");
        let snapshot = SceneSnapshot {
            chat_base_seq: 10,
            chat: vec![hit(), hit(), line(ChatChannel::Say, "filtered")].into(),
            ..SceneSnapshot::default()
        };
        let mut released = [hit(), hit()];
        for copy in &mut released {
            copy.local_seq = 13;
        }
        let held = std::collections::BTreeSet::from([10, 11]);
        let hidden = std::collections::BTreeSet::from([10, 11, 12]);
        let toasts = Toasts {
            lines: &released,
            pushed: 2,
            held: Some(&held),
        };
        let reading = response(Some(&snapshot), Some(&hidden), toasts, 0, 50);
        assert_eq!(seqs(&reading), [12, 13, 14]);
        let out = reading["lines"].as_array().unwrap();
        assert_eq!(out[0]["hidden"], true, "a filtered line stays listed");
        assert_eq!(out[1]["text"], "You hit.");
        assert_eq!(out[2]["text"], "You hit.");
    }

    #[test]
    fn since_and_limit_select_the_newest_lines() {
        let snapshot = snapshot();
        assert_eq!(
            seqs(&response(Some(&snapshot), None, NO_TOASTS, 12, 50)),
            [12, 13, 14]
        );
        assert_eq!(
            seqs(&response(Some(&snapshot), None, NO_TOASTS, 0, 2)),
            [13, 14]
        );
        let empty = response(Some(&SceneSnapshot::default()), None, NO_TOASTS, 0, 50);
        assert!(empty["last"].is_null());
    }

    #[test]
    fn local_toasts_and_own_say_join_the_log_in_panel_order() {
        let snapshot = snapshot();
        let mut toast = line(
            ChatChannel::GameMessage {
                log_mode: Some(123),
            },
            "You cannot cast lots.",
        );
        toast.local_seq = 12;
        let mut say = line(ChatChannel::Say, "Me : hi");
        say.local_seq = 15;
        let lines = [toast, say];
        let toasts = Toasts {
            lines: &lines,
            pushed: 2,
            held: None,
        };
        let reading = response(Some(&snapshot), None, toasts, 0, 50);
        assert_eq!(reading["last"], 16);
        let out = reading["lines"].as_array().unwrap();
        assert_eq!(out.len(), 7);
        assert_eq!(out[2]["text"], "You cannot cast lots.");
        assert_eq!(out[2]["mode"], 123);
        assert_eq!(out[2]["seq"], 12);
        assert_eq!(out[6]["text"], "Me : hi");
        assert_eq!(out[6]["mode"], 1);
        assert_eq!(
            seqs(&response(Some(&snapshot), None, toasts, 15, 50)),
            [15, 16]
        );
    }

    #[test]
    fn echo_is_mode_206_and_own_lines_carry_the_speaker_prefix() {
        let snapshot = SceneSnapshot::default();
        let echo = line(ChatChannel::Echo, "Pugil zz");
        let mut own = line(ChatChannel::Say, "hello");
        own.sender = "Lobbyrone".into();
        own.local_seq = 1;
        let mut party = line(ChatChannel::Party, "hi");
        party.sender = "Lobbyrone".into();
        party.local_seq = 2;
        let mut shout = line(ChatChannel::Shout, "yo");
        shout.sender = "Lobbyrone".into();
        shout.local_seq = 3;
        let lines = [echo, own, party, shout];
        let toasts = Toasts {
            lines: &lines,
            pushed: 4,
            held: None,
        };
        let out = response(Some(&snapshot), None, toasts, 0, 50);
        let out = out["lines"].as_array().unwrap();
        assert_eq!(out[0]["mode"], 206);
        assert_eq!(out[0]["text"], "Pugil zz");
        assert_eq!(out[1]["mode"], 1);
        assert_eq!(out[1]["text"], "Lobbyrone : hello");
        assert_eq!(out[2]["mode"], 5);
        assert_eq!(out[2]["text"], "(Lobbyrone) hi");
        assert!(out[3]["mode"].is_null());
    }
}
