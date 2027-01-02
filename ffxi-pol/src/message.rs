//! PlayOnline in-game messages (cmd 3): the 0x48-byte header, its 96-character
//! name, the three request bodies and the message body.
//!
//! The wire rules are a static reading, recorded in
//! `docs/playonline-message-wire-form-implement-ae58-w7-20270102.md` and
//! checked against polcore build `73b1864b` in
//! `docs/playonline-content-list-build-check-implement-ae58-w8-20270102.md`.
//! No request here has been sent to a PlayOnline service.
//!
//! Member ids, names and message text are private. No type here prints them.

use crate::error::{Error, Result};

/// A header on the wire: the ids are masked with a fixed key.
pub const HEADER_LEN: usize = 0x48;
/// A header's name: its wire form in base64 without padding.
pub const NAME_LEN: usize = 96;
/// One record of the list reply.
pub const RECORD_LEN: usize = 0x108;
/// The number of headers the game asks for.
pub const LIST_CAP: u16 = 16;

const RECORD_NAME_OFFSET: usize = 0x08;
const NAME_ALPHABET: &[u8; 64] =
    b"TSG8IncW3HFKokOg79qzeCmZs2yBYEQVAUxR5rbwi4P@jMDLtpvad0f_J1hlN6uX";
const NAME_BITS: u32 = 6;
const ID_KEY: u64 = 0x1C27_3E45_6789_1133;

const SENDER_ID_OFFSET: usize = 0x00;
const RECEIVER_ID_OFFSET: usize = 0x08;
const SENDER_NAME_OFFSET: usize = 0x10;
const TITLE_OFFSET: usize = 0x20;
const TEXT_FIELD_LEN: usize = 0x10;
const SENT_AT_OFFSET: usize = 0x34;
const BODY_LEN_OFFSET: usize = 0x38;
const SENDER_HANDLE_OFFSET: usize = 0x3C;
const RECEIVER_HANDLE_OFFSET: usize = 0x3D;
const FLAGS_OFFSET: usize = 0x3E;
const KIND_SHIFT: u16 = 7;
const KIND_MASK: u16 = 0x1F;
const VALID_FLAG: u16 = 0x8000;

/// The request bodies, without the checksum that the transport appends.
const REQUEST_LEN: usize = 0x19C;
const DELETE_REQUEST_LEN: usize = 0x194;
const REQUEST_ID_OFFSET: usize = 0x08;
const REQUEST_PATH_OFFSET: usize = 0x10;
const REQUEST_CAP_OFFSET: usize = 0x190;
const REQUEST_SIZE_OFFSET: usize = 0x194;
const PATH_PREFIX: &[u8] = b"O/m/";

/// The byte that ends the title in a message body.
const TITLE_END: u8 = 0x07;
const TITLE_MAX: usize = 127;
const TEXT_MAX: usize = 4095;

/// The type in bits 7..11 of a header's flag word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MessageKind(pub u8);

impl MessageKind {
    /// The one type whose receiver id is not a masked member id. A group id is
    /// likely; its meaning is not known.
    pub const UNMASKED_RECEIVER: Self = Self(17);
}

/// A message header. It keeps the wire bytes, so the fields whose meaning is
/// unknown survive the round trip through the name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct MessageHeader {
    wire: [u8; HEADER_LEN],
}

impl std::fmt::Debug for MessageHeader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MessageHeader")
            .field("kind", &self.kind().0)
            .field("body_len", &self.body_len())
            .finish_non_exhaustive()
    }
}

impl MessageHeader {
    pub fn from_wire(wire: [u8; HEADER_LEN]) -> Self {
        Self { wire }
    }

    pub fn to_wire(&self) -> [u8; HEADER_LEN] {
        self.wire
    }

    /// Decode a name. Characters after the 96th are ignored, as the Viewer
    /// ignores them.
    pub fn from_file_name(name: &[u8]) -> Result<Self> {
        let name = name
            .get(..NAME_LEN)
            .ok_or_else(|| Error::protocol("a message name is 96 characters"))?;
        let mut wire = [0u8; HEADER_LEN];
        let mut bits = 0u32;
        let mut held = 0u32;
        let mut out = wire.iter_mut();
        for &c in name {
            let digit = NAME_ALPHABET
                .iter()
                .position(|&a| a == c)
                .ok_or_else(|| Error::protocol("a message name has an unknown character"))?;
            bits = (bits << NAME_BITS) | digit as u32;
            held += NAME_BITS;
            if held >= u8::BITS {
                held -= u8::BITS;
                if let Some(byte) = out.next() {
                    *byte = (bits >> held) as u8;
                }
            }
        }
        Ok(Self { wire })
    }

    /// The name, most significant bits first. It is case-sensitive.
    pub fn file_name(&self) -> String {
        let mut name = String::with_capacity(NAME_LEN);
        let mut bits = 0u32;
        let mut held = 0u32;
        for &byte in &self.wire {
            bits = (bits << u8::BITS) | u32::from(byte);
            held += u8::BITS;
            while held >= NAME_BITS {
                held -= NAME_BITS;
                let digit = (bits >> held) as usize % NAME_ALPHABET.len();
                name.push(char::from(NAME_ALPHABET[digit]));
            }
        }
        name
    }

    fn u16_at(&self, offset: usize) -> u16 {
        u16::from_le_bytes([self.wire[offset], self.wire[offset + 1]])
    }

    fn u32_at(&self, offset: usize) -> u32 {
        u32::from_le_bytes(self.wire[offset..offset + 4].try_into().unwrap())
    }

    fn u64_at(&self, offset: usize) -> u64 {
        u64::from_le_bytes(self.wire[offset..offset + 8].try_into().unwrap())
    }

    /// A NUL-terminated text field, as the bytes the sender wrote.
    fn text_at(&self, offset: usize) -> &[u8] {
        let field = &self.wire[offset..offset + TEXT_FIELD_LEN];
        let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
        &field[..end]
    }

    pub fn kind(&self) -> MessageKind {
        MessageKind(((self.u16_at(FLAGS_OFFSET) >> KIND_SHIFT) & KIND_MASK) as u8)
    }

    pub fn is_valid(&self) -> bool {
        self.u16_at(FLAGS_OFFSET) & VALID_FLAG != 0
    }

    pub fn sender_id(&self) -> u64 {
        self.u64_at(SENDER_ID_OFFSET) ^ ID_KEY
    }

    pub fn receiver_id(&self) -> u64 {
        let raw = self.u64_at(RECEIVER_ID_OFFSET);
        if self.kind() == MessageKind::UNMASKED_RECEIVER {
            raw
        } else {
            raw ^ ID_KEY
        }
    }

    pub fn sender_name(&self) -> &[u8] {
        self.text_at(SENDER_NAME_OFFSET)
    }

    pub fn title(&self) -> &[u8] {
        self.text_at(TITLE_OFFSET)
    }

    /// The send time in seconds. Unix time, as the reference showed it.
    pub fn sent_at(&self) -> u32 {
        self.u32_at(SENT_AT_OFFSET)
    }

    pub fn body_len(&self) -> u32 {
        self.u32_at(BODY_LEN_OFFSET)
    }

    /// The member id a read or delete request names.
    fn request_id(&self, own_id: u64) -> u64 {
        if self.kind() == MessageKind::UNMASKED_RECEIVER {
            own_id
        } else {
            self.receiver_id()
        }
    }
}

/// Write the member id and the `O/m/` path that all three requests carry.
fn put_target(body: &mut [u8], member_id: u64, name: &str) {
    body[REQUEST_ID_OFFSET..REQUEST_ID_OFFSET + 8].copy_from_slice(&member_id.to_le_bytes());
    let path = &mut body[REQUEST_PATH_OFFSET..];
    path[..PATH_PREFIX.len()].copy_from_slice(PATH_PREFIX);
    path[PATH_PREFIX.len()..PATH_PREFIX.len() + name.len()].copy_from_slice(name.as_bytes());
}

/// The list request (sub 3) for at most `cap` headers.
pub fn list_request(own_id: u64, cap: u16) -> [u8; REQUEST_LEN] {
    let mut body = [0u8; REQUEST_LEN];
    put_target(&mut body, own_id, "");
    body[REQUEST_CAP_OFFSET..REQUEST_CAP_OFFSET + 2].copy_from_slice(&cap.to_le_bytes());
    body
}

/// The read request (sub 0). The handle bytes are receiver then sender.
pub fn read_request(header: &MessageHeader, own_id: u64) -> [u8; REQUEST_LEN] {
    let mut body = [0u8; REQUEST_LEN];
    body[0] = header.wire[RECEIVER_HANDLE_OFFSET];
    body[1] = header.wire[SENDER_HANDLE_OFFSET];
    put_target(&mut body, header.request_id(own_id), &header.file_name());
    body[REQUEST_SIZE_OFFSET..REQUEST_SIZE_OFFSET + 4]
        .copy_from_slice(&header.body_len().to_le_bytes());
    body
}

/// The delete request (sub 2). The handle bytes are sender then receiver, the
/// opposite order to the read request.
pub fn delete_request(header: &MessageHeader, own_id: u64) -> [u8; DELETE_REQUEST_LEN] {
    let mut body = [0u8; DELETE_REQUEST_LEN];
    body[0] = header.wire[SENDER_HANDLE_OFFSET];
    body[1] = header.wire[RECEIVER_HANDLE_OFFSET];
    put_target(&mut body, header.request_id(own_id), &header.file_name());
    body
}

/// Decode the records of a list reply. A header without the valid bit is not a
/// message.
pub fn parse_list(records: &[u8]) -> Result<Vec<MessageHeader>> {
    let (records, rest) = records.as_chunks::<RECORD_LEN>();
    if !rest.is_empty() {
        return Err(Error::protocol(
            "the message list reply is not whole 0x108-byte records",
        ));
    }
    let mut headers = Vec::with_capacity(records.len());
    for record in records {
        let header = MessageHeader::from_file_name(&record[RECORD_NAME_OFFSET..])?;
        if header.is_valid() {
            headers.push(header);
        }
    }
    Ok(headers)
}

/// The parts of a message body, as the bytes the sender wrote.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct MessageBody<'a> {
    pub title: &'a [u8],
    pub text: &'a [u8],
    /// The optional binary data after the text.
    pub attachment: &'a [u8],
}

impl<'a> MessageBody<'a> {
    /// Split `title 0x07 text 0x00 attachment`.
    pub fn parse(body: &'a [u8]) -> Result<Self> {
        let title_end = body
            .iter()
            .position(|&b| b == TITLE_END)
            .filter(|&end| end <= TITLE_MAX)
            .ok_or_else(|| Error::protocol("a message body has no title end"))?;
        let rest = &body[title_end + 1..];
        let text_end = rest
            .iter()
            .position(|&b| b == 0)
            .filter(|&end| end <= TEXT_MAX)
            .ok_or_else(|| Error::protocol("a message body has no text end"))?;
        Ok(Self {
            title: &body[..title_end],
            text: &rest[..text_end],
            attachment: &rest[text_end + 1..],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The synthetic header of `scripts/pol-stub/one-message.json`.
    const WIRE_HEX: &str = concat!(
        "36ad8467453e271c35ad8467453e271c",
        "4b756c757574776f0000000000000000",
        "48656c6c6f0000000000000000000000",
        "0100000080ec366b1d00000000008080",
        "0000000000000000",
    );
    const NAME: &str = concat!(
        "kPfI2deuHpt0@s9w9zJwWIM0BWC0EWEL",
        "TTTTTTTTTTS32mpjBtTTTTTTTTTTTTTT",
        "T7TTT38jkbjETTTTTTGTATTTTTTTTTTT",
    );
    const OWN_ID: u64 = 0x0102_0304_0506_0708;

    fn wire() -> [u8; HEADER_LEN] {
        let mut out = [0u8; HEADER_LEN];
        hex::decode_to_slice(WIRE_HEX, &mut out).unwrap();
        out
    }

    /// The fixture header with handle 2 sending to handle 5.
    fn with_handles() -> MessageHeader {
        let mut raw = wire();
        raw[0x3C] = 2;
        raw[0x3D] = 5;
        MessageHeader::from_wire(raw)
    }

    fn path(body: &[u8]) -> &[u8] {
        let field = &body[0x10..0x190];
        &field[..field.iter().position(|&b| b == 0).unwrap()]
    }

    #[test]
    fn a_wire_header_decodes_with_plain_ids() {
        let header = MessageHeader::from_wire(wire());
        assert_eq!(header.sender_id(), 900_101);
        assert_eq!(header.receiver_id(), 900_102);
        assert_eq!(header.sender_name(), b"Kuluutwo");
        assert_eq!(header.title(), b"Hello");
        assert_eq!(header.sent_at(), 1_798_761_600);
        assert_eq!(header.body_len(), 29);
        assert_eq!(header.kind(), MessageKind(1));
        assert!(header.is_valid());
    }

    #[test]
    fn the_name_round_trips_to_the_header() {
        let header = MessageHeader::from_wire(wire());
        assert_eq!(header.file_name(), NAME);
        assert_eq!(
            MessageHeader::from_file_name(NAME.as_bytes()).unwrap(),
            header
        );

        let every_byte: [u8; HEADER_LEN] = std::array::from_fn(|i| (i * 37 + 11) as u8);
        let odd = MessageHeader::from_wire(every_byte);
        let again = MessageHeader::from_file_name(odd.file_name().as_bytes()).unwrap();
        assert_eq!(again.to_wire(), every_byte);
    }

    #[test]
    fn a_short_or_foreign_name_is_refused_and_extra_characters_are_ignored() {
        assert!(MessageHeader::from_file_name(&NAME.as_bytes()[..95]).is_err());
        assert!(MessageHeader::from_file_name(NAME.replacen('k', "/", 1).as_bytes()).is_err());
        let long = format!("{NAME}XYZ");
        let header = MessageHeader::from_file_name(long.as_bytes()).unwrap();
        assert_eq!(header.to_wire(), wire());
    }

    #[test]
    fn a_header_never_prints_its_ids_or_text() {
        let shown = format!("{:?}", MessageHeader::from_wire(wire()));
        for private in ["900101", "900102", "Kuluutwo", "Hello"] {
            assert!(!shown.contains(private), "{shown}");
        }
    }

    #[test]
    fn the_list_request_carries_the_own_id_the_path_and_the_cap() {
        let body = list_request(OWN_ID, LIST_CAP);
        assert_eq!(&body[..8], &[0; 8]);
        assert_eq!(&body[0x08..0x10], &OWN_ID.to_le_bytes());
        assert_eq!(path(&body), b"O/m/");
        assert_eq!(&body[0x190..0x194], &[16, 0, 0, 0]);
        assert_eq!(&body[0x194..], &[0; 8]);
    }

    #[test]
    fn the_read_and_delete_requests_order_the_handles_oppositely() {
        let header = with_handles();
        let want_path = format!("O/m/{}", header.file_name());

        let read = read_request(&header, OWN_ID);
        assert_eq!(read.len() + 4, 0x1A0);
        assert_eq!(&read[..2], &[5, 2]);
        assert_eq!(&read[0x08..0x10], &900_102u64.to_le_bytes());
        assert_eq!(path(&read), want_path.as_bytes());
        assert_eq!(&read[0x190..0x194], &[0; 4]);
        assert_eq!(&read[0x194..0x198], &29u32.to_le_bytes());

        let delete = delete_request(&header, OWN_ID);
        assert_eq!(delete.len() + 4, 0x198);
        assert_eq!(&delete[..2], &[2, 5]);
        assert_eq!(&delete[0x08..0x190], &read[0x08..0x190]);
        assert_eq!(&delete[0x190..], &[0; 4]);
    }

    #[test]
    fn the_unmasked_receiver_type_names_the_own_id() {
        let mut raw = wire();
        raw[0x3E..0x40].copy_from_slice(&(VALID_FLAG | (17 << KIND_SHIFT)).to_le_bytes());
        let header = MessageHeader::from_wire(raw);
        assert_eq!(header.kind(), MessageKind::UNMASKED_RECEIVER);
        assert_eq!(header.receiver_id(), 900_102 ^ ID_KEY);
        assert_eq!(
            &read_request(&header, OWN_ID)[0x08..0x10],
            &OWN_ID.to_le_bytes()
        );
    }

    #[test]
    fn a_list_record_without_the_valid_bit_is_skipped() {
        let mut invalid = wire();
        invalid[0x3F] = 0;
        let record = |header: [u8; HEADER_LEN]| {
            let mut out = [0u8; RECORD_LEN];
            let name = MessageHeader::from_wire(header).file_name();
            out[0x08..0x08 + NAME_LEN].copy_from_slice(name.as_bytes());
            out
        };
        let headers = parse_list(&[record(invalid), record(wire())].concat()).unwrap();
        assert_eq!(headers, [MessageHeader::from_wire(wire())]);
        assert!(parse_list(&[0u8; RECORD_LEN - 1]).is_err());
    }

    #[test]
    fn a_body_splits_into_title_text_and_attachment() {
        let body = MessageBody::parse(b"Hello\x07Synthetic message text\0\x01\x02").unwrap();
        assert!(body.title == b"Hello");
        assert!(body.text == b"Synthetic message text");
        assert!(body.attachment == [1, 2]);
        assert!(MessageBody::parse(b"no title end\0").is_err());
        assert!(MessageBody::parse(b"title\x07no text end").is_err());
        assert!(MessageBody::parse(&[[b'a'; 128].as_slice(), b"\x07\0"].concat()).is_err());
    }
}
