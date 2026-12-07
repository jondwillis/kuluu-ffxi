//! Server text lines the reference prints from s2c 0x012, 0x014 and 0x016
//! (docs/packet-handlers-paired-survey-131d-w240-20261206.json, `raw_text`;
//! golden docs/trial-goldens/packet-raw-text-0x012-0x014-0x016-ref.json).
//!
//! The reference prints 0x012 as chat mode 201 and the other two as mode 191.
//! Offsets are measured in the sub-packet body, which excludes the 4-byte
//! sub-packet header.

use crate::state::{ChatChannel, ChatLine};

/// Text start of s2c 0x012 (packet offset 4).
const GM_TEXT: usize = 0;
/// Text start of s2c 0x014 (packet offset 0x0C).
const TEXT_0X014: usize = 8;
/// Text start of s2c 0x016 (packet offset 7).
const TEXT_0X016: usize = 3;
/// The reference bounds 0x016 text to this many bytes.
const MAX_0X016: usize = 0x97;

/// The log line for one of the three packets, or `None` for another opcode.
/// An empty text prints nothing. The reference ends the 0x012 line with a
/// newline, which is kept so the logged text matches the observation.
pub(crate) fn raw_text_line(opcode: u16, body: &[u8]) -> Option<ChatLine> {
    let (start, limit, mode, newline) = match opcode {
        0x012 => (GM_TEXT, usize::MAX, 201, true),
        0x014 => (TEXT_0X014, usize::MAX, 191, false),
        0x016 => (TEXT_0X016, MAX_0X016, 191, false),
        _ => return None,
    };
    let rest = body.get(start..)?;
    let rest = &rest[..rest.len().min(limit)];
    let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    let mut text = String::from_utf8_lossy(&rest[..end]).into_owned();
    if newline {
        text.push('\n');
    }
    Some(ChatLine::plain(
        ChatChannel::GameMessage {
            log_mode: Some(mode),
        },
        "",
        text,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(at: usize, text: &str) -> Vec<u8> {
        let mut b = vec![0u8; at];
        b.extend_from_slice(text.as_bytes());
        b.resize(b.len() + 8, 0);
        b
    }

    fn mode(line: &ChatLine) -> Option<u8> {
        match line.channel {
            ChatChannel::GameMessage { log_mode } => log_mode,
            _ => None,
        }
    }

    #[test]
    fn gm_text_prints_as_mode_201_with_a_newline() {
        let line = raw_text_line(0x012, &body(0, "Raw text 0x012 probe line")).unwrap();
        assert_eq!(mode(&line), Some(201));
        assert_eq!(line.text, "Raw text 0x012 probe line\n");
    }

    #[test]
    fn the_other_two_print_as_mode_191() {
        let a = raw_text_line(0x014, &body(8, "Raw text 0x014 probe line")).unwrap();
        let b = raw_text_line(0x016, &body(3, "Raw text 0x016 probe line")).unwrap();
        assert_eq!(mode(&a), Some(191));
        assert_eq!(a.text, "Raw text 0x014 probe line");
        assert_eq!(mode(&b), Some(191));
        assert_eq!(b.text, "Raw text 0x016 probe line");
    }

    #[test]
    fn text_0x016_is_bounded_and_empty_text_prints_nothing() {
        let long = "x".repeat(0x200);
        let line = raw_text_line(0x016, &body(3, &long)).unwrap();
        assert_eq!(line.text.len(), MAX_0X016);
        assert!(raw_text_line(0x014, &body(8, "")).is_none());
        assert!(raw_text_line(0x014, &[0; 4]).is_none());
        assert!(raw_text_line(0x018, &body(0, "x")).is_none());
    }
}
