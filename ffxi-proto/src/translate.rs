//! The `/translate` packets: the c2s request and the s2c reply.
//!
//! The request layout is the observed bytes of the reference on pin 4cb22de,
//! game 30261102_0 (docs/packet-handlers-paired-observations-20261205-survey-131d-w25.json,
//! docs/packet-handlers-paired-observations-survey-67d9-p25-20261205.json). Offsets count
//! from the byte after the 4-byte packet header.

use crate::autotranslate::{PHRASE_CLOSE, PHRASE_OPEN};

/// c2s 0x02B, the dictionary request.
pub const C2S_REQUEST: u16 = 0x02B;
/// s2c 0x047, the answer to one request.
pub const S2C_REPLY: u16 = 0x047;

/// Term field width in both packets.
pub const TERM_LEN: usize = 64;
/// Body length of the request: two language bytes, two zero bytes and the term.
pub const REQUEST_BODY_LEN: usize = 4 + TERM_LEN;

/// The language the typed term is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TermLanguage {
    Japanese,
    English,
}

impl TermLanguage {
    fn index(self) -> u8 {
        match self {
            TermLanguage::Japanese => 0,
            TermLanguage::English => 1,
        }
    }

    fn from_index(index: u8) -> Option<Self> {
        match index {
            0 => Some(TermLanguage::Japanese),
            1 => Some(TermLanguage::English),
            _ => None,
        }
    }
}

/// The body of a c2s 0x02B request. The source language is the first byte and
/// the target is always English; the reference sends `01 01` for an English
/// term and `00 01` for a Japanese one.
pub fn encode_request_body(term: &str, from: TermLanguage) -> [u8; REQUEST_BODY_LEN] {
    let mut body = [0u8; REQUEST_BODY_LEN];
    body[0] = from.index();
    body[1] = TermLanguage::English.index();
    let bytes = term.as_bytes();
    let len = bytes.len().min(TERM_LEN);
    body[4..4 + len].copy_from_slice(&bytes[..len]);
    body
}

/// The server's answer to one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslateReply {
    /// The item number of the match, zero when the term is unknown.
    pub item_no: u16,
    pub from: TermLanguage,
    /// The term as the request carried it.
    pub term: String,
}

impl TranslateReply {
    /// Decode a reply body, the bytes after the 4-byte header.
    pub fn decode(body: &[u8]) -> Option<Self> {
        let item_no = u16::from_le_bytes(body.get(0..2)?.try_into().ok()?);
        let from = TermLanguage::from_index(*body.get(2)?)?;
        let field = body.get(4..4 + TERM_LEN)?;
        let end = field.iter().position(|b| *b == 0).unwrap_or(TERM_LEN);
        let term = String::from_utf8_lossy(&field[..end]).into_owned();
        Some(Self {
            item_no,
            from,
            term,
        })
    }

    /// The chat-log line the reference prints for the reply (log mode 121).
    /// A found term prints by `item_name`, the installed name of `item_no`,
    /// between the Auto-Translate phrase marks; without a name the typed term
    /// prints with each word capitalised. An unknown term prints as typed, and
    /// its arrow runs from the request language to English
    /// (docs/network-tints-translate-paired-implement-084c-w445-20261225.json).
    pub fn line(&self, item_name: Option<&str>) -> String {
        if self.item_no != 0 {
            let name = item_name.map_or_else(|| capitalise_words(&self.term), str::to_owned);
            return format!(
                "{PHRASE_OPEN}{name}{PHRASE_CLOSE} has been added to your Auto-Translate dictionary."
            );
        }
        let from = match self.from {
            TermLanguage::Japanese => 'J',
            TermLanguage::English => 'E',
        };
        format!("The item {} does not exist. ({from})\u{21d2}(E)", self.term)
    }
}

fn capitalise_words(text: &str) -> String {
    text.split(' ')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect(),
                None => String::new(),
            }
        })
        .collect::<Vec<String>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_body_matches_the_reference_capture() {
        let body = encode_request_body("Cure", TermLanguage::English);
        assert_eq!(&body[..8], &[1, 1, 0, 0, b'C', b'u', b'r', b'e']);
        assert!(body[8..].iter().all(|b| *b == 0));
        let ja = encode_request_body("cure", TermLanguage::Japanese);
        assert_eq!(&ja[..4], &[0, 1, 0, 0]);
    }

    fn reply(item_no: u16, from: u8, term: &str) -> TranslateReply {
        let mut body = vec![0u8; 4 + TERM_LEN * 2];
        body[..2].copy_from_slice(&item_no.to_le_bytes());
        body[2] = from;
        body[3] = 1;
        body[4..4 + term.len()].copy_from_slice(term.as_bytes());
        TranslateReply::decode(&body).unwrap()
    }

    #[test]
    fn a_found_term_prints_the_item_name_as_a_phrase() {
        let line = reply(0x1234, 1, "POTION").line(Some("Potion"));
        assert_eq!(
            line,
            format!(
                "{PHRASE_OPEN}Potion{PHRASE_CLOSE} has been added to your Auto-Translate dictionary."
            )
        );
        assert_eq!(
            crate::autotranslate::readable(&line),
            "{Potion} has been added to your Auto-Translate dictionary."
        );
    }

    #[test]
    fn a_found_term_without_an_installed_name_is_capitalised() {
        assert_eq!(
            crate::autotranslate::readable(&reply(0x1234, 1, "onion sword").line(None)),
            "{Onion Sword} has been added to your Auto-Translate dictionary."
        );
    }

    #[test]
    fn an_unknown_term_prints_as_typed_with_an_arrow_to_english() {
        for (from, arrow) in [(1, "(E)\u{21d2}(E)"), (0, "(J)\u{21d2}(E)")] {
            assert_eq!(
                reply(0, from, "Zzqqx").line(None),
                format!("The item Zzqqx does not exist. {arrow}")
            );
        }
        let mut short = [0u8; 10];
        short[2] = 1;
        assert!(TranslateReply::decode(&short).is_none());
    }
}
