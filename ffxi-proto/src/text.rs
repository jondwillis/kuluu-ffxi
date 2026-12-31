//! The game's text coding: Shift-JIS plus its own rows. One owner for the chat wire, macro files and
//! DAT double-byte codes (docs/chat-moogle-macro-paired-observations-20261222.json).

use crate::assist_channel::RankIcon;

/// First of eight private-use characters that stand for the game's element
/// icons, in the order fire, ice, wind, earth, lightning, water, light, dark.
/// Unicode has no characters for them; a display sink selects their drawing.
pub const ELEMENT_ICON_BASE: char = '\u{E000}';
pub const ELEMENT_ICON_COUNT: u32 = 8;

/// Private-use characters that stand for the game's ON and OFF marks, which
/// dialog list rows use (docs/dialog-symbol-observations.json
/// nvjp6_ef29_ef2a). Like the element icons, a display sink selects their
/// drawing.
pub const STATE_MARK_ON: char = '\u{E008}';
pub const STATE_MARK_OFF: char = '\u{E009}';

const ELEMENT_ICON_LEAD: u8 = 0xEF;
const ELEMENT_ICON_FIRST_TRAIL: u8 = 0x1F;
const STATE_MARK_ON_TRAIL: u8 = 0x29;
const STATE_MARK_OFF_TRAIL: u8 = 0x2A;
const NAME_QUOTE_LEAD: u8 = 0x87;
const NAME_QUOTE_OPEN_TRAIL: u8 = 0xB2;
const NAME_QUOTE_CLOSE_TRAIL: u8 = 0xB3;

/// The row that holds the Windows-1252 upper half, so the accented Latin
/// letters. Every range was read from the reference's own font and typed input
/// (docs/text-coding-paired-observations-20261222.json).
const LATIN_LEAD: u8 = 0x85;
/// Trail 0x40..=0x7E holds U+0080..=U+00BE, then 0x80 holds U+00BF: the trail
/// skips 0x7F, which Shift-JIS never uses.
const LOW_TRAIL_OFFSET: u8 = 0x40;
const INVERTED_QUESTION: (u8, char) = (0x80, '\u{BF}');
/// Trail 0x9F..=0xDE holds U+00C0..=U+00FF.
const HIGH_TRAIL_OFFSET: u8 = 0x21;

/// A second row for U+00C0..=U+00FF that some game strings use. The reference draws it with the
/// cells of the [`LATIN_LEAD`] row (docs/charts/chat-text-control-codes-dropped.md) and never
/// writes it. The kanji of this lead start at trail 0x9F.
const LATIN_LETTER_LEAD: u8 = 0x88;
const LATIN_LETTER_FIRST_TRAIL: u8 = 0x40;
/// The trail behind the skipped 0x7F.
const LATIN_LETTER_LAST: (u8, char) = (0x80, '\u{FF}');

/// The character the reference sends and stores for input it cannot code.
const UNCODED: u8 = b'?';

const AUTOTRANSLATE_MARKER: u8 = 0xFD;
const AUTOTRANSLATE_TAG_LEN: usize = 6;

/// Private-use block that carries one raw byte per character, so that a stored
/// line keeps its auto-translate tags and unmapped pairs through an edit.
const RAW_BYTE_BASE: u32 = 0xF700;

pub fn is_sjis_lead(b: u8) -> bool {
    matches!(b, 0x81..=0x9F | 0xE0..=0xFC)
}

fn latin_char(trail: u8) -> Option<char> {
    match trail {
        0x40..=0x5F => windows_1252_symbol(trail + LOW_TRAIL_OFFSET),
        0x60..=0x7E => Some(char::from(trail + LOW_TRAIL_OFFSET)),
        t if t == INVERTED_QUESTION.0 => Some(INVERTED_QUESTION.1),
        0x9F..=0xDE => Some(char::from(trail + HIGH_TRAIL_OFFSET)),
        _ => None,
    }
}

/// `None` for the five bytes that Windows-1252 leaves undefined.
fn windows_1252_symbol(byte: u8) -> Option<char> {
    let bytes = [byte];
    let (text, _) = encoding_rs::WINDOWS_1252.decode_without_bom_handling(&bytes);
    text.chars().next().filter(|c| !c.is_control())
}

fn latin_letter(trail: u8) -> Option<char> {
    match trail {
        LATIN_LETTER_FIRST_TRAIL..=0x7E => {
            Some(char::from(trail - LATIN_LETTER_FIRST_TRAIL + 0xC0))
        }
        t if t == LATIN_LETTER_LAST.0 => Some(LATIN_LETTER_LAST.1),
        _ => None,
    }
}

/// The trail byte the reference writes for a typed character: Latin-1 only.
fn latin_trail(c: char) -> Option<u8> {
    let code = u8::try_from(c).ok()?;
    match code {
        0xA0..=0xBE => Some(code - LOW_TRAIL_OFFSET),
        0xBF => Some(INVERTED_QUESTION.0),
        0xC0..=0xFF => Some(code - HIGH_TRAIL_OFFSET),
        _ => None,
    }
}

/// The game's own drawing for a double-byte code outside the standard: the
/// accented Latin rows, the element icons, the ON and OFF marks, the mentor
/// rank flags and the curved double quotation marks around names.
fn game_symbol(pair: [u8; 2]) -> Option<char> {
    match pair {
        [LATIN_LEAD, trail] => latin_char(trail),
        [LATIN_LETTER_LEAD, trail] => latin_letter(trail),
        [NAME_QUOTE_LEAD, NAME_QUOTE_OPEN_TRAIL] => Some('\u{201C}'),
        [NAME_QUOTE_LEAD, NAME_QUOTE_CLOSE_TRAIL] => Some('\u{201D}'),
        [ELEMENT_ICON_LEAD, STATE_MARK_ON_TRAIL] => Some(STATE_MARK_ON),
        [ELEMENT_ICON_LEAD, STATE_MARK_OFF_TRAIL] => Some(STATE_MARK_OFF),
        [ELEMENT_ICON_LEAD, trail] => {
            if let Some(rank) = RankIcon::from_index(trail) {
                return Some(rank.marker());
            }
            let index = u32::from(trail.checked_sub(ELEMENT_ICON_FIRST_TRAIL)?);
            (index < ELEMENT_ICON_COUNT)
                .then(|| char::from_u32(ELEMENT_ICON_BASE as u32 + index))
                .flatten()
        }
        _ => None,
    }
}

/// The character a double-byte pair encodes: a game symbol, else the standard
/// Shift-JIS character. `None` for a missing trail byte and for other pairs
/// the standard leaves unassigned.
pub fn sjis_pair(lead: u8, trail: Option<u8>) -> Option<char> {
    let pair = [lead, trail?];
    game_symbol(pair).or_else(|| standard_char(&pair))
}

fn standard_char(bytes: &[u8]) -> Option<char> {
    let (text, malformed) = encoding_rs::SHIFT_JIS.decode_without_bom_handling(bytes);
    let mut chars = text.chars();
    match (malformed, chars.next(), chars.next()) {
        (false, Some(ch), None) => Some(ch),
        _ => None,
    }
}

/// Decodes game bytes that hold no auto-translate tag. A byte that codes
/// nothing becomes U+FFFD.
pub fn decode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b < 0x80 {
            out.push(char::from(b));
        } else if is_sjis_lead(b) {
            match sjis_pair(b, bytes.get(i + 1).copied()) {
                Some(c) => {
                    out.push(c);
                    i += 1;
                }
                None => {
                    out.push(char::REPLACEMENT_CHARACTER);
                    i += usize::from(i + 1 < bytes.len());
                }
            }
        } else {
            out.push(standard_char(&[b]).unwrap_or(char::REPLACEMENT_CHARACTER));
        }
        i += 1;
    }
    out
}

fn raw_byte_char(b: u8) -> char {
    char::from_u32(RAW_BYTE_BASE + u32::from(b)).unwrap_or(char::REPLACEMENT_CHARACTER)
}

fn raw_byte(c: char) -> Option<u8> {
    u8::try_from(u32::from(c).checked_sub(RAW_BYTE_BASE)?).ok()
}

fn tag_at(bytes: &[u8]) -> Option<&[u8]> {
    let tag = bytes.get(..AUTOTRANSLATE_TAG_LEN)?;
    (tag[0] == AUTOTRANSLATE_MARKER && tag[AUTOTRANSLATE_TAG_LEN - 1] == AUTOTRANSLATE_MARKER)
        .then_some(tag)
}

/// Decodes a stored line without loss: [`encode`] returns the same bytes.
/// ASCII and accented Latin become their characters. A tag or another pair
/// becomes raw-byte characters, which [`display`] turns into readable text.
pub fn decode_stored(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        let latin = bytes
            .get(i + 1)
            .filter(|_| b == LATIN_LEAD)
            .and_then(|&trail| latin_char(trail).filter(|&c| latin_trail(c) == Some(trail)));
        if let Some(c) = latin {
            out.push(c);
            i += 2;
        } else if b < 0x80 {
            out.push(char::from(b));
            i += 1;
        } else {
            let len = match tag_at(&bytes[i..]) {
                Some(tag) => tag.len(),
                None if is_sjis_lead(b) => 2.min(bytes.len() - i),
                None => 1,
            };
            out.extend(bytes[i..i + len].iter().map(|&b| raw_byte_char(b)));
            i += len;
        }
    }
    out
}

/// Whether `c` carries one raw stored byte, part of a tag or of an unmapped
/// pair that an edit must keep whole.
pub fn is_raw_byte(c: char) -> bool {
    raw_byte(c).is_some()
}

/// The number of characters in the unit at the start of `text`: a whole tag, a
/// whole raw pair, or one character. Editing and truncation keep a unit whole.
fn unit_chars(text: &str) -> usize {
    let mut raw = [0u8; AUTOTRANSLATE_TAG_LEN];
    let mut count = 0;
    for (slot, c) in raw.iter_mut().zip(text.chars()) {
        let Some(b) = raw_byte(c) else { break };
        *slot = b;
        count += 1;
    }
    if tag_at(&raw[..count]).is_some() {
        AUTOTRANSLATE_TAG_LEN
    } else if count >= 2 && is_sjis_lead(raw[0]) {
        2
    } else {
        usize::from(!text.is_empty())
    }
}

fn units(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let end = rest
            .char_indices()
            .nth(unit_chars(rest))
            .map_or(rest.len(), |(at, _)| at);
        let (unit, after) = rest.split_at(end);
        rest = after;
        Some(unit)
    })
}

/// The UTF-8 length of the unit that ends `text`, or zero for empty text.
pub fn last_unit_len(text: &str) -> usize {
    units(text).last().map_or(0, str::len)
}

/// The UTF-8 length of the unit that starts `text`, or zero for empty text.
pub fn first_unit_len(text: &str) -> usize {
    units(text).next().map_or(0, str::len)
}

fn encode_into(out: &mut Vec<u8>, c: char) {
    if let Some(b) = raw_byte(c) {
        out.push(b);
    } else if let Some(tag) = crate::autotranslate::draft_token_tag(c) {
        out.extend(tag);
    } else if c.is_ascii() {
        out.push(c as u8);
    } else if let Some(trail) = latin_trail(c) {
        out.extend([LATIN_LEAD, trail]);
    } else {
        out.push(UNCODED);
    }
}

/// Codes text as the reference codes typed input.
pub fn encode(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    text.chars().for_each(|c| encode_into(&mut out, c));
    out
}

/// Codes the longest prefix of `text` that fits `max` bytes without splitting a
/// unit. Also returns the count of characters that were coded.
pub fn encode_within(text: &str, max: usize) -> (Vec<u8>, usize) {
    let mut out = Vec::with_capacity(text.len().min(max));
    let mut chars = 0;
    for unit in units(text) {
        let bytes = encode(unit);
        if out.len() + bytes.len() > max {
            break;
        }
        out.extend(bytes);
        chars += unit.chars().count();
    }
    (out, chars)
}

const IDEOGRAPHIC_SPACE: char = '\u{3000}';
const HALF_WIDTH_KATAKANA_FIRST: char = '\u{FF61}';
/// The full-width character for each half-width katakana byte 0xA1..=0xDF, in
/// byte order (retail FFXiMain 30261102_0, table 0x1036F3F0). Voicing marks
/// stay separate characters.
const FULL_WIDTH_KATAKANA: &str =
    "。「」、・ヲァィゥェォャュョッーアイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン゛゜";

/// The draft characters for text an input method committed, as the reference
/// stores its Shift-JIS bytes (docs/charts/chat-ime-text.md). A two-byte
/// character becomes its raw-byte pair, so [`encode`] returns those bytes.
/// Typed text does not take this route.
pub fn compose_ime(committed: &str) -> String {
    let mut out = String::with_capacity(committed.len() * 2);
    for c in committed.chars().filter(|c| !c.is_control()) {
        let c = match c {
            IDEOGRAPHIC_SPACE => ' ',
            _ => u32::from(c)
                .checked_sub(u32::from(HALF_WIDTH_KATAKANA_FIRST))
                .and_then(|index| FULL_WIDTH_KATAKANA.chars().nth(index as usize))
                .unwrap_or(c),
        };
        let mut utf8 = [0u8; 4];
        let (bytes, _, unmappable) = encoding_rs::SHIFT_JIS.encode(c.encode_utf8(&mut utf8));
        match (unmappable, &*bytes) {
            (false, &[lead, trail]) => out.extend([lead, trail].map(raw_byte_char)),
            (false, &[b]) if b.is_ascii_graphic() || b == b' ' => out.push(char::from(b)),
            (false, _) => {}
            // What the system code page gives the reference for a character
            // it does not hold.
            (true, _) => out.push(char::from(UNCODED)),
        }
    }
    out
}

/// The byte length of a readable line with its auto-translate phrases written
/// out, which the reference's line limit also counts.
pub fn written_len(text: &str) -> usize {
    display(text)
        .chars()
        .map(|c| if c.is_ascii() { 1 } else { 2 })
        .sum()
}

/// A stored or drafted line as the player reads it: each raw-byte run shows its
/// auto-translate phrase or double-byte characters, and so does a draft token.
pub fn display(text: &str) -> String {
    crate::autotranslate::readable(&display_marked(text))
}

/// [`display`] with each phrase between the phrase markers of
/// [`crate::autotranslate::decode_marked`].
pub fn display_marked(text: &str) -> String {
    use crate::autotranslate::{draft_token_text, PHRASE_CLOSE, PHRASE_OPEN};
    let mut out = String::with_capacity(text.len());
    let mut raw = Vec::new();
    for c in text.chars() {
        if let Some(b) = raw_byte(c) {
            raw.push(b);
            continue;
        }
        flush_raw(&mut out, &mut raw);
        match draft_token_text(c) {
            Some(phrase) => {
                out.push(PHRASE_OPEN);
                out.push_str(&phrase);
                out.push(PHRASE_CLOSE);
            }
            None => out.push(c),
        }
    }
    flush_raw(&mut out, &mut raw);
    out
}

fn flush_raw(out: &mut String, raw: &mut Vec<u8>) {
    if !raw.is_empty() {
        out.push_str(&crate::autotranslate::decode_marked(
            raw,
            &crate::autotranslate::FrozenNames,
        ));
        raw.clear();
    }
}

/// The chat line the receiver of `text` decodes, phrase markers included.
pub fn as_sent(text: &str) -> String {
    crate::autotranslate::decode_marked(&encode(text), &crate::autotranslate::FrozenNames)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_on_and_off_codes_decode_to_their_marks() {
        assert_eq!(
            decode(&[0xEF, 0x29, b' ', 0xEF, 0x2A]),
            format!("{STATE_MARK_ON} {STATE_MARK_OFF}")
        );
        assert_eq!(decode(&[0xEF, 0x2B]), "\u{FFFD}");
    }

    /// Zone 230 entry 16818 of game 30261102_0 compares the flags of the three
    /// mentor ranks.
    #[test]
    fn the_mentor_rank_flags_decode_to_their_icons() {
        let flags: Vec<_> = decode(b"\xEF/ > \xEF9 > \xEFC")
            .split(" > ")
            .map(|flag| flag.chars().next().and_then(RankIcon::from_marker))
            .collect();
        assert_eq!(flags, [1, 2, 3].map(|rank| Some(RankIcon::new(rank, 1))));
        assert_eq!(decode(&[0xEF, 0x4D]), "\u{FFFD}");
    }

    const TAG: [u8; 6] = [0xFD, 0x02, 0x02, 0x01, 0x11, 0xFD];
    const E_ACUTE: [u8; 2] = [0x85, 0xC8];

    #[test]
    fn accented_latin_uses_the_0x85_row_in_both_directions() {
        assert_eq!(decode(b"caf\x85\xC8"), "caf\u{e9}");
        assert_eq!(encode("caf\u{e9}"), b"caf\x85\xC8");
    }

    #[test]
    fn the_second_letter_row_decodes_to_the_same_letters() {
        assert_eq!(decode(b"jalape\x88\x71os"), "jalape\u{f1}os");
        assert_eq!(
            decode(b"\x88\x60\x88\x64\x88\x67\x88\x68\x88\x69"),
            "\u{e0}\u{e4}\u{e7}\u{e8}\u{e9}"
        );
        assert_eq!(decode(b"\x88\x40\x88\x7E\x88\x80"), "\u{c0}\u{fe}\u{ff}");
        assert_eq!(decode(b"\x88\x81"), "\u{fffd}");
        assert_eq!(decode(b"\x88\x9F"), "\u{4e9c}");
    }

    #[test]
    fn every_latin_character_round_trips() {
        let text: String = ('\u{A0}'..='\u{FF}').collect();
        assert_eq!(decode(&encode(&text)), text);
        assert!(!encode(&text).contains(&0));
    }

    #[test]
    fn each_range_of_the_row_matches_the_reference() {
        for (c, trail) in [
            ('\u{a1}', 0x61),
            ('\u{be}', 0x7E),
            ('\u{bf}', 0x80),
            ('\u{c0}', 0x9F),
            ('\u{ff}', 0xDE),
        ] {
            assert_eq!(encode(&c.to_string()), [0x85, trail], "{c}");
            assert_eq!(decode(&[0x85, trail]), c.to_string());
        }
        assert_eq!(decode(&[0x85, 0x40]), "\u{20ac}");
        assert_eq!(encode(&decode_stored(&[0x85, 0x40])), [0x85, 0x40]);
        assert_eq!(decode(&[0x85, 0x81]), "\u{fffd}");
    }

    #[test]
    fn a_character_without_a_code_becomes_a_question_mark() {
        assert_eq!(encode("\u{65e5}\u{672c}"), b"??");
        assert_eq!(encode("\u{80}\u{20ac}"), b"??");
        assert_eq!(as_sent("caf\u{e9}+\u{65e5}\u{672c}"), "caf\u{e9}+??");
    }

    #[test]
    fn committed_kana_and_kanji_store_their_shift_jis_pairs() {
        let draft = compose_ime("\u{304b}\u{306a}\u{6f22}\u{5b57}a");
        assert_eq!(encode(&draft), b"\x82\xA9\x82\xC8\x8A\xBF\x8E\x9Aa");
        assert_eq!(display(&draft), "\u{304b}\u{306a}\u{6f22}\u{5b57}a");
        assert_eq!(last_unit_len(&draft[..draft.len() - 1]), 6);
    }

    #[test]
    fn committed_spaces_and_half_width_katakana_take_their_stored_form() {
        assert_eq!(encode(&compose_ime("a\u{3000}b")), b"a b");
        assert_eq!(
            encode(&compose_ime("\u{ff61}\u{ff76}\u{ff9e}\u{ff9f}")),
            b"\x81\x42\x83\x4A\x81\x4A\x81\x4B"
        );
        assert_eq!(FULL_WIDTH_KATAKANA.chars().count(), 0xDF - 0xA1 + 1);
    }

    #[test]
    fn committed_text_without_a_code_becomes_a_question_mark() {
        assert_eq!(encode(&compose_ime("\u{1f600}\n")), b"?");
    }

    #[test]
    fn full_width_question_mark_decodes() {
        assert_eq!(decode(&[0x81, 0x48]), "\u{ff1f}");
    }

    #[test]
    fn stored_lines_keep_the_three_reference_byte_strings() {
        for bytes in [
            [b"/s ".as_slice(), &TAG].concat(),
            [b"/s caf".as_slice(), &E_ACUTE].concat(),
            b"/s ??".to_vec(),
            b"/s \x81\x48".to_vec(),
        ] {
            assert_eq!(encode(&decode_stored(&bytes)), bytes);
        }
        assert_eq!(
            display(&decode_stored(&[b"/s ".as_slice(), &TAG].concat())),
            "/s {All right!}"
        );
        assert_eq!(decode_stored(b"caf\x85\xC8"), "caf\u{e9}");
    }

    #[test]
    fn a_draft_token_shows_and_stores_like_the_stored_tag() {
        let draft = format!("/s {}", crate::autotranslate::draft_token(1, 0x11));
        let stored = [b"/s ".as_slice(), &TAG].concat();
        assert_eq!(encode(&draft), stored);
        assert_eq!(display(&draft), "/s {All right!}");
        assert_eq!(
            display_marked(&draft),
            display_marked(&decode_stored(&stored))
        );
        assert!(decode_stored(&stored).chars().skip(3).all(is_raw_byte));
    }

    #[test]
    fn typed_braces_stay_ascii() {
        assert_eq!(encode("{All right!}"), b"{All right!}");
    }

    #[test]
    fn a_tag_is_one_unit_for_editing_and_truncation() {
        let line = decode_stored(&[b"ab".as_slice(), &TAG].concat());
        assert_eq!(last_unit_len(&line), line.len() - 2);
        assert_eq!(first_unit_len(&line[2..]), line.len() - 2);
        assert_eq!(encode_within(&line, 7), (b"ab".to_vec(), 2));
        assert_eq!(encode_within(&line, 8).0.len(), 8);
        assert_eq!(encode_within("ab\u{e9}", 3), (b"ab".to_vec(), 2));
    }
}
