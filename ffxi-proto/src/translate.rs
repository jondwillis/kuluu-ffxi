//! The `/translate` packets: the c2s request and the s2c reply.
//!
//! The request layout is the observed bytes of the reference on pin 4cb22de,
//! game 30261102_0 (docs/packet-handlers-paired-observations-20261205-survey-131d-w25.json,
//! docs/packet-handlers-paired-observations-survey-67d9-p25-20261205.json). Offsets count
//! from the byte after the 4-byte packet header.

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
    /// The found form is observed for an English term, the missing form for
    /// a Japanese one; the missing form of an English term has the direction
    /// `(E)=>(J)` by symmetry and was not observed.
    pub fn line(&self) -> String {
        if self.item_no != 0 {
            return format!(
                "{{{}}} has been added to your Auto-Translate dictionary.",
                capitalise_words(&self.term)
            );
        }
        let (from, to) = match self.from {
            TermLanguage::Japanese => ('J', 'E'),
            TermLanguage::English => ('E', 'J'),
        };
        format!(
            "The item {} does not exist. ({from})\u{21d2}({to})",
            self.term
        )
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

    #[test]
    fn reply_lines_match_the_reference() {
        let mut body = vec![0u8; 4 + TERM_LEN * 2];
        body[0] = 0x34;
        body[1] = 0x12;
        body[2] = 1;
        body[3] = 1;
        body[4..8].copy_from_slice(b"cure");
        let found = TranslateReply::decode(&body).unwrap();
        assert_eq!(
            found.line(),
            "{Cure} has been added to your Auto-Translate dictionary."
        );
        body[0] = 0;
        body[1] = 0;
        body[2] = 0;
        let missing = TranslateReply::decode(&body).unwrap();
        assert_eq!(
            missing.line(),
            "The item cure does not exist. (J)\u{21d2}(E)"
        );
        assert!(TranslateReply::decode(&body[..10]).is_none());
    }
}
