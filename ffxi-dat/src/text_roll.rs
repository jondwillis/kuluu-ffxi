//! The text files of the event text roll, 0x71 cases 0x50 to 0x55
//! (docs/charts/npc-event-text-roll.md).

use crate::DatRoot;

/// The file of text id 0; each further id is the next file.
const FILE_ID_BASE: u32 = 100_498;
/// Empty lines before the file text.
const LEAD_LINES: usize = 20;
/// Stands for the name of the player's character.
const NAME_BYTE: u8 = b'+';

/// One line of a text roll.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RollLine {
    pub text: String,
    /// A line that starts with a TAB ends at the right column.
    pub right_aligned: bool,
}

/// The lines of the roll for `text_id`, or `None` when the install has no such file.
pub fn load(root: &DatRoot, text_id: u16, player_name: &str) -> Option<Vec<RollLine>> {
    let location = root.resolve(FILE_ID_BASE + u32::from(text_id)).ok()?;
    let bytes = std::fs::read(location.path_under(root)).ok()?;
    Some(parse(&bytes, player_name))
}

/// Split a text file into roll lines. CR LF, LF and CR each end a line, and the
/// piece after the last end is a line too.
pub fn parse(bytes: &[u8], player_name: &str) -> Vec<RollLine> {
    let mut lines = vec![RollLine::default(); LEAD_LINES];
    let mut start = 0;
    let mut at = 0;
    while at < bytes.len() {
        if !matches!(bytes[at], b'\r' | b'\n') {
            at += 1;
            continue;
        }
        lines.push(line(&bytes[start..at], player_name));
        at += if bytes[at..].starts_with(b"\r\n") {
            2
        } else {
            1
        };
        start = at;
    }
    lines.push(line(&bytes[start..], player_name));
    lines
}

fn line(bytes: &[u8], player_name: &str) -> RollLine {
    let (bytes, right_aligned) = match bytes.strip_prefix(b"\t") {
        Some(rest) => (rest, true),
        None => (bytes, false),
    };
    let mut text = String::with_capacity(bytes.len());
    for &byte in bytes {
        match byte {
            NAME_BYTE => text.push_str(player_name),
            // The reference takes these from other glyphs of its font. The two
            // letters are read from the names that use them.
            b'[' => text.push('\u{e9}'),
            b'~' => text.push('\u{fc}'),
            b'{' | b'@' => text.push(' '),
            // Every other byte is Latin-1, so 0xA9 is the copyright sign.
            other => text.push(char::from(other)),
        }
    }
    RollLine {
        text,
        right_aligned,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(lines: &[RollLine]) -> Vec<&str> {
        lines[LEAD_LINES..]
            .iter()
            .map(|line| line.text.as_str())
            .collect()
    }

    #[test]
    fn each_line_end_splits_and_twenty_empty_lines_lead() {
        let lines = parse(b"one\r\ntwo\nthree\rfour\r\n", "Name");
        assert_eq!(texts(&lines), ["one", "two", "three", "four", ""]);
        assert!(lines[..LEAD_LINES]
            .iter()
            .all(|line| *line == RollLine::default()));
    }

    #[test]
    fn special_bytes_take_the_name_and_other_glyphs() {
        let lines = parse(b"+, hero\nCl[m~n{t@\xa9\n\tright", "Ayame");
        assert_eq!(
            texts(&lines),
            ["Ayame, hero", "Cl\u{e9}m\u{fc}n t \u{a9}", "right"]
        );
        assert!(lines[LEAD_LINES + 2].right_aligned);
    }
}
