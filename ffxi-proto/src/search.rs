//! FFXI search-server TCP protocol: frame crypto plus the Auction House
//! list/history request and response layouts, per LSB
//! `vendor/server/src/search/search_handler.{h,cpp}` and
//! `vendor/server/src/search/packets/auction_{list,history}.{h,cpp}`, and the
//! party list (TCP_GROUP_LIST) from reference captures recorded in
//! `docs/party-member-list-wire.json`, and the Current Area and World player
//! searches from the captures in
//! `docs/slash-command-november-followup-observations.json`.

use crate::{blowfish, md5};

include!(concat!(env!("OUT_DIR"), "/search_handler_table.rs"));

pub const FRAME_LEN_OFFSET: usize = 0x00;
pub const MAGIC_OFFSET: usize = 0x04;
// vendor/server/src/search/search_handler.cpp SearchHandler::encrypt — "IXFF"
pub const MAGIC_IXFF: u32 = 0x4646_5849;
pub const REQUEST_TYPE_OFFSET: usize = 0x0B;

pub const FRAME_HEADER_SIZE: usize = 8;
pub const INTEGRITY_HASH_SIZE: usize = 16;
pub const TRAILER_KEY_SIZE: usize = 4;
// vendor/server/src/search/search_handler.cpp SearchHandler::read_func — `length < 28`
pub const MIN_FRAME_LEN: usize = 28;

// vendor/server/src/search/search_handler.cpp SearchHandler::validatePacket — hash at `length - 0x14`
pub const HASH_FROM_END: usize = 0x14;
// vendor/server/src/search/search_handler.cpp SearchHandler::decrypt — response-key word at `length - 0x18`
pub const SERVER_KEY_FROM_END: usize = 0x18;

// vendor/server/src/search/search_handler.cpp SearchHandler::decrypt — key splice offsets
pub const CLIENT_KEY_SPLICE: usize = 16;
pub const SERVER_KEY_SPLICE: usize = 20;
pub const REQUEST_KEY_HASH_LEN: usize = 20;
pub const FULL_KEY_LEN: usize = 24;

// vendor/server/src/search/search_handler.cpp SearchHandler::decrypt — `(length - 12) / 4` words,
// rounded down to an even count, enciphered from word offset 2
const CIPHER_SKIP: usize = FRAME_HEADER_SIZE + TRAILER_KEY_SIZE;

// vendor/server/src/search/search_handler.cpp SearchHandler::HandleAuctionHouseRequest AHCatID
pub const AH_LIST_SORT_COUNT_OFFSET: usize = 0x12;
pub const AH_LIST_CATEGORY_OFFSET: usize = 0x16;
pub const AH_LIST_PARAMS_OFFSET: usize = 0x18;
pub const AH_LIST_PARAM_STRIDE: usize = 8;

// vendor/server/src/search/search_handler.cpp SearchHandler::HandleAuctionHouseRequest — the only sort ids the
// server acts on (3=race, 4=job, 7=defense, 8=resistance are listed but ignored)
pub const SORT_LEVEL_DESC: u32 = 2;
pub const SORT_DAMAGE_DESC: u32 = 5;
pub const SORT_DELAY_DESC: u32 = 6;
pub const SORT_NAME: u32 = 9;
/// The defense and resistance sort ids the server lists but ignores; the client still keeps them
/// in its per-category sort file (docs/auction-sort-and-tell-name-files-implement-084c-w680-20261226.md).
pub const SORT_DEFENSE_DESC: u32 = 7;
pub const SORT_RESISTANCE_DESC: u32 = 8;

// vendor/server/src/search/search_handler.cpp SearchHandler::HandleAuctionHouseHistory ItemID
pub const AH_HISTORY_ITEM_ID_OFFSET: usize = 0x12;
pub const AH_HISTORY_STACK_OFFSET: usize = 0x15;
const AH_HISTORY_REQUEST_PAYLOAD_END: usize = 0x18;

pub const RESPONSE_BODY_SIZE_OFFSET: usize = 0x08;
pub const RESPONSE_FLAGS_OFFSET: usize = 0x0A;
// vendor/server/src/search/packets/auction_list.cpp CAHItemsListPacket::SetItemCount — final-packet marker
pub const RESPONSE_FINAL_FLAG: u8 = 0x80;
pub const RESPONSE_TYPE_OFFSET: usize = 0x0B;

// vendor/server/src/search/packets/auction_list.cpp m_offset
pub const AH_LIST_RESPONSE_TYPE: u8 = 0x95;
pub const AH_LIST_TOTAL_COUNT_OFFSET: usize = 0x0E;
pub const AH_LIST_ITEMS_OFFSET: usize = 0x18;
pub const AH_LIST_ITEM_SIZE: usize = 0x0A;
pub const AH_LIST_ITEMS_PER_PACKET: usize = 20;

// vendor/server/src/search/packets/auction_history.cpp CAHHistoryPacket::CAHHistoryPacket
pub const AH_HISTORY_RESPONSE_TYPE: u8 = 0x85;
// vendor/server/src/search/packets/auction_history.cpp CAHHistoryPacket::CAHHistoryPacket ("masked as val & 0x1F")
pub const AH_RESPONSE_TYPE_REQUEST_MASK: u8 = 0x1F;
pub const AH_HISTORY_ITEM_OFFSET: usize = 0x18;
pub const AH_HISTORY_OPEN_LISTINGS_OFFSET: usize = 0x1A;
pub const AH_HISTORY_CATEGORY_OFFSET: usize = 0x1E;
pub const AH_HISTORY_ROWS_OFFSET: usize = 0x20;
pub const AH_HISTORY_ROW_SIZE: usize = 40;
pub const AH_HISTORY_ROW_SELLER_OFFSET: usize = 0x08;
pub const AH_HISTORY_ROW_BUYER_OFFSET: usize = 0x18;
pub const AH_HISTORY_NAME_FIELD_SIZE: usize = 16;
pub const AH_HISTORY_MAX_ROWS: usize = 10;

// TCP_GROUP_LIST, the Party > Member List query. Layouts and captures:
// docs/party-member-list-wire.json. Bytes 0x08..0x0B match in both reference
// captures; the server reads only the ids from 0x10 on.
pub const GROUP_LIST_REQUEST_LEN: usize = 0x4C;
pub const GROUP_LIST_REQUEST_SIZE_OFFSET: usize = 0x08;
pub const GROUP_LIST_REQUEST_SIZE: u16 = 0x24;
pub const GROUP_LIST_REQUEST_FLAGS_OFFSET: usize = 0x0A;
pub const GROUP_LIST_REQUEST_FLAGS: u8 = 0x80;
pub const GROUP_LIST_PARTY_ID_OFFSET: usize = 0x10;
/// The request carries four u32 group selectors from 0x10: party, alliance,
/// linkshell one, linkshell two. A selector of zero asks for nothing.
pub const GROUP_LIST_SELECTOR_OFFSET: usize = GROUP_LIST_PARTY_ID_OFFSET;
pub const GROUP_LIST_SELECTOR_COUNT: usize = 4;

pub const GROUP_LIST_RESPONSE_TYPE: u8 = 0x80 | TCP_GROUP_LIST;
pub const GROUP_LIST_COUNT_OFFSET: usize = 0x0E;
pub const GROUP_LIST_ENTRIES_OFFSET: usize = 0x18;

// Player search: the request behind /search, /sea and /sea all. Captures and
// decoded fields: docs/slash-command-november-followup-observations.json
// `player_search`, replayed from testdata/search/player_search_*.hex.
pub const PLAYER_SEARCH_REQUEST_LEN: usize = 0x4C;
/// The query ends at this offset plus the condition length; the reference
/// writes that end at [`PLAYER_SEARCH_QUERY_END_OFFSET`].
pub const PLAYER_SEARCH_CONDITIONS_OFFSET: usize = 0x11;
/// Condition bytes the fixed frame holds before its trailing key, hash and
/// padding words (0x18 bytes from the end).
pub const PLAYER_SEARCH_MAX_CONDITIONS: usize =
    PLAYER_SEARCH_REQUEST_LEN - 0x18 - PLAYER_SEARCH_CONDITIONS_OFFSET;
pub const PLAYER_SEARCH_QUERY_END_OFFSET: usize = 0x08;
pub const PLAYER_SEARCH_FLAGS_OFFSET: usize = 0x0A;
pub const PLAYER_SEARCH_FLAGS: u8 = 0x80;
/// The request type byte of the name search the Link menu sends.
pub const PLAYER_SEARCH_NAME_TYPE: u8 = 0x00;
pub const PLAYER_SEARCH_CONDITION_LEN_OFFSET: usize = 0x10;
/// The type byte of every observed player-search answer, for both request types.
pub const PLAYER_SEARCH_RESPONSE_TYPE: u8 = 0x80;
pub const PLAYER_SEARCH_COUNT_OFFSET: usize = 0x0E;

/// Field tags of a search-result player entry. Each field is a 5-bit tag and
/// a fixed-width value, packed most significant bit first.
pub mod player_tag {
    pub const NAME: u8 = 0x00;
    pub const AREA: u8 = 0x01;
    pub const NATION: u8 = 0x02;
    pub const JOB: u8 = 0x03;
    pub const LEVEL: u8 = 0x04;
    pub const RACE: u8 = 0x05;
    pub const FLAGS1: u8 = 0x06;
    pub const ID: u8 = 0x08;
    /// Three 8-bit linkshell ranks, then three 32-bit linkshell ids.
    pub const LINKSHELLS: u8 = 0x0D;
    pub const UNKNOWN_0E: u8 = 0x0E;
    pub const RANK: u8 = 0x10;
    pub const COMMENT: u8 = 0x11;
    pub const FLAGS2: u8 = 0x16;
    pub const LANGUAGE: u8 = 0x17;
}

/// Bits of [`SearchPlayer::flags1`]. The captures show `PARTY_LEADER`,
/// `IN_PARTY` and `ANONYMOUS`; the others follow the trial server's
/// writer (LSB 73e01519 `CDataLoader::GetPartyList`).
pub mod player_flag {
    pub const MENTOR: u16 = 0x0001;
    pub const PARTY_LEADER: u16 = 0x0008;
    pub const HAS_COMMENT: u16 = 0x0010;
    pub const AUTO_PARTY: u16 = 0x0020;
    pub const AWAY: u16 = 0x0100;
    pub const DISCONNECTING: u16 = 0x0800;
    pub const IN_PARTY: u16 = 0x2000;
    /// The server omits nation, job, level, race and rank for this player.
    pub const ANONYMOUS: u16 = 0x4000;
    pub const SEEKING_PARTY: u16 = 0x8000;
}

/// The FLAGS2 bit LSB sets for a muted character
/// (vendor/server/src/search/data_loader.cpp).
pub const MUTED_SEARCH_FLAG: u32 = 0x2000_0000;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SearchError {
    #[error("frame is {0} bytes, minimum {MIN_FRAME_LEN}")]
    TooShort(usize),
    #[error("length field {field} does not match frame size {actual}")]
    LengthMismatch { field: u16, actual: usize },
    #[error("integrity hash mismatch")]
    BadHash,
    #[error("magic {0:#010x} is not IXFF")]
    BadMagic(u32),
    #[error("trailer key {got:#010x} does not echo client key {want:#010x}")]
    KeyEchoMismatch { got: u32, want: u32 },
    #[error("response type {got:#04x}, expected {want:#04x}")]
    UnexpectedType { got: u8, want: u8 },
    #[error("body size field {field} is inconsistent with a {actual}-byte frame")]
    BadBodySize { field: u16, actual: usize },
    #[error("player entry at {offset:#x}: {reason}")]
    BadPlayerEntry { offset: usize, reason: &'static str },
}

fn rd_u16(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes(buf[off..off + 2].try_into().unwrap())
}

fn rd_u32(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(buf[off..off + 4].try_into().unwrap())
}

fn cipher_words(frame: &mut [u8], state: &blowfish::State, decrypt: bool) {
    let mut words = (frame.len() - CIPHER_SKIP) / 4;
    words -= words % 2;
    for w in (0..words).step_by(2) {
        let off = FRAME_HEADER_SIZE + w * 4;
        let mut xl = rd_u32(frame, off);
        let mut xr = rd_u32(frame, off + 4);
        if decrypt {
            blowfish::decipher(&mut xl, &mut xr, &state.p, &state.s);
        } else {
            blowfish::encipher(&mut xl, &mut xr, &state.p, &state.s);
        }
        frame[off..off + 4].copy_from_slice(&xl.to_le_bytes());
        frame[off + 4..off + 8].copy_from_slice(&xr.to_le_bytes());
    }
}

/// Per-connection key state. Mirrors the server's `SearchHandler::key` evolution
/// (vendor/server/src/search/search_handler.cpp SearchHandler::decrypt): each request splices the
/// client trailer key at [16..20) and the request's `len-0x18` word at [20..24),
/// and the response is enciphered under MD5 of the full 24 bytes.
pub struct SearchCrypto {
    key: [u8; FULL_KEY_LEN],
}

impl Default for SearchCrypto {
    fn default() -> Self {
        Self {
            key: SEARCH_BASE_KEY,
        }
    }
}

impl SearchCrypto {
    pub fn new() -> Self {
        Self::default()
    }

    fn encode_request(
        &mut self,
        len: usize,
        request_type: u8,
        client_key: u32,
        seed: u32,
        write_fields: impl FnOnce(&mut [u8]),
    ) -> Vec<u8> {
        debug_assert!(len >= MIN_FRAME_LEN);
        let mut frame = vec![0u8; len];
        frame[FRAME_LEN_OFFSET..FRAME_LEN_OFFSET + 2].copy_from_slice(&(len as u16).to_le_bytes());
        frame[MAGIC_OFFSET..MAGIC_OFFSET + 4].copy_from_slice(&MAGIC_IXFF.to_le_bytes());
        frame[REQUEST_TYPE_OFFSET] = request_type;
        write_fields(&mut frame);
        // The server splices the plaintext `len-0x18` word into key[20..24) for
        // the response; any value works as long as both sides use the same one.
        frame[len - SERVER_KEY_FROM_END..len - SERVER_KEY_FROM_END + 4]
            .copy_from_slice(&seed.to_le_bytes());
        let hash = md5::md5(&frame[FRAME_HEADER_SIZE..len - HASH_FROM_END]);
        frame[len - HASH_FROM_END..len - HASH_FROM_END + INTEGRITY_HASH_SIZE]
            .copy_from_slice(&hash);

        self.key[CLIENT_KEY_SPLICE..CLIENT_KEY_SPLICE + 4]
            .copy_from_slice(&client_key.to_le_bytes());
        self.key[SERVER_KEY_SPLICE..SERVER_KEY_SPLICE + 4].copy_from_slice(&seed.to_le_bytes());

        let bf_key = md5::md5(&self.key[..REQUEST_KEY_HASH_LEN]);
        let state = blowfish::State::new(&bf_key);
        cipher_words(&mut frame, &state, false);
        frame[len - TRAILER_KEY_SIZE..].copy_from_slice(&client_key.to_le_bytes());
        frame
    }

    pub fn encode_ah_list_request(
        &mut self,
        category: u8,
        sorts: &[u32],
        client_key: u32,
    ) -> Vec<u8> {
        self.encode_ah_list(TCP_AH_REQUEST, category, sorts, client_key)
    }

    /// The follow-up page request. Retail asks for the catalog one 20-item page
    /// at a time; a server that pages on demand sends nothing further until
    /// this arrives (observation record
    /// .agents/skills/retail-observe/references/auction-house.md). Body is the
    /// original request's — `HandleAuctionHouseRequest` re-reads category and
    /// sort params for both types (search_handler.cpp SearchHandler::read_func TCP_AH_REQUEST).
    pub fn encode_ah_list_more_request(
        &mut self,
        category: u8,
        sorts: &[u32],
        client_key: u32,
    ) -> Vec<u8> {
        self.encode_ah_list(TCP_AH_REQUEST_MORE, category, sorts, client_key)
    }

    fn encode_ah_list(
        &mut self,
        request_type: u8,
        category: u8,
        sorts: &[u32],
        client_key: u32,
    ) -> Vec<u8> {
        let payload_end = AH_LIST_PARAMS_OFFSET + AH_LIST_PARAM_STRIDE * sorts.len();
        let len = payload_end + SERVER_KEY_FROM_END;
        self.encode_request(len, request_type, client_key, client_key, |frame| {
            frame[AH_LIST_SORT_COUNT_OFFSET] = sorts.len() as u8;
            frame[AH_LIST_CATEGORY_OFFSET] = category;
            for (i, sort) in sorts.iter().enumerate() {
                let off = AH_LIST_PARAMS_OFFSET + AH_LIST_PARAM_STRIDE * i;
                frame[off..off + 4].copy_from_slice(&sort.to_le_bytes());
            }
        })
    }

    pub fn encode_ah_history_request(
        &mut self,
        item_id: u16,
        stack: bool,
        client_key: u32,
    ) -> Vec<u8> {
        let request_type = if stack {
            TCP_AH_HISTORY_STACK
        } else {
            TCP_AH_HISTORY_SINGLE
        };
        let len = AH_HISTORY_REQUEST_PAYLOAD_END + SERVER_KEY_FROM_END;
        self.encode_request(len, request_type, client_key, client_key, |frame| {
            frame[AH_HISTORY_ITEM_ID_OFFSET..AH_HISTORY_ITEM_ID_OFFSET + 2]
                .copy_from_slice(&item_id.to_le_bytes());
            frame[AH_HISTORY_STACK_OFFSET] = stack as u8;
        })
    }

    /// TCP_GROUP_LIST for one party: the request the reference sends for
    /// Party > Member List, with the party id from s2c 0x0E1.
    pub fn encode_group_list_request(&mut self, party_id: u32, client_key: u32) -> Vec<u8> {
        self.encode_group_list_request_seeded(party_id, client_key, client_key)
    }

    /// As [`Self::encode_group_list_request`], with an explicit `len-0x18`
    /// word. The reference sends a word apart from its client key; tests use
    /// this to reproduce its bytes.
    pub fn encode_group_list_request_seeded(
        &mut self,
        party_id: u32,
        client_key: u32,
        seed: u32,
    ) -> Vec<u8> {
        self.encode_selector_request([party_id, 0, 0, 0], client_key, seed)
    }

    /// TCP_GROUP_LIST for linkshell `shell_id` in slot one: the request the
    /// reference sends for Link List. The capture in
    /// `testdata/search/linkshell_list_singleton.hex` replays it.
    pub fn encode_linkshell_list_request(&mut self, shell_id: u32, client_key: u32) -> Vec<u8> {
        self.encode_linkshell_list_request_seeded(shell_id, client_key, client_key)
    }

    /// As [`Self::encode_linkshell_list_request`], with an explicit `len-0x18` word.
    pub fn encode_linkshell_list_request_seeded(
        &mut self,
        shell_id: u32,
        client_key: u32,
        seed: u32,
    ) -> Vec<u8> {
        self.encode_selector_request([0, 0, shell_id, 0], client_key, seed)
    }

    /// TCP_ID_LIST for up to [`ID_LIST_MAX`] of `ids`.
    pub fn encode_id_list_request(&mut self, ids: &[u32], client_key: u32) -> Vec<u8> {
        let ids = &ids[..ids.len().min(ID_LIST_MAX)];
        // The key word at `len - 0x18` follows the ids; frames stay on the
        // cipher's eight-byte words.
        let len = (ID_LIST_IDS_OFFSET + 4 * ids.len() + SERVER_KEY_FROM_END).next_multiple_of(8);
        self.encode_request(len, ID_LIST_REQUEST_TYPE, client_key, client_key, |frame| {
            frame[ID_LIST_COUNT_OFFSET..ID_LIST_COUNT_OFFSET + 2]
                .copy_from_slice(&(ids.len() as u16).to_le_bytes());
            for (i, id) in ids.iter().enumerate() {
                let at = ID_LIST_IDS_OFFSET + 4 * i;
                frame[at..at + 4].copy_from_slice(&id.to_le_bytes());
            }
        })
    }

    /// The search comment of the character `id`, on a connection of its own.
    pub fn encode_player_comment_request(&mut self, id: u32, client_key: u32) -> Vec<u8> {
        self.encode_player_comment_request_seeded(id, client_key, client_key)
    }

    /// As [`Self::encode_player_comment_request`], with an explicit `len-0x18` word.
    pub fn encode_player_comment_request_seeded(
        &mut self,
        id: u32,
        client_key: u32,
        seed: u32,
    ) -> Vec<u8> {
        self.encode_request(
            PLAYER_SEARCH_REQUEST_LEN,
            PLAYER_COMMENT_REQUEST_TYPE,
            client_key,
            seed,
            |frame| {
                let end = (PLAYER_COMMENT_REQUEST_ID_OFFSET + size_of::<u32>()) as u16;
                frame[PLAYER_SEARCH_QUERY_END_OFFSET..PLAYER_SEARCH_QUERY_END_OFFSET + 2]
                    .copy_from_slice(&end.to_le_bytes());
                frame[PLAYER_SEARCH_FLAGS_OFFSET] = PLAYER_SEARCH_FLAGS;
                frame[PLAYER_COMMENT_REQUEST_ID_OFFSET..end as usize]
                    .copy_from_slice(&id.to_le_bytes());
            },
        )
    }

    /// A player search with the reference's conditions for `request`.
    pub fn encode_player_search_request(
        &mut self,
        request: PlayerSearchRequest,
        client_key: u32,
    ) -> Vec<u8> {
        self.encode_player_search_request_seeded(request, client_key, client_key)
    }

    /// As [`Self::encode_player_search_request`], with an explicit `len-0x18` word.
    pub fn encode_player_search_request_seeded(
        &mut self,
        request: PlayerSearchRequest,
        client_key: u32,
        seed: u32,
    ) -> Vec<u8> {
        let (request_type, conditions) = request.wire();
        let names = request.name_list();
        let names_at = PLAYER_SEARCH_CONDITIONS_OFFSET + conditions.len();
        let end = names_at + names.len();
        // Every captured frame was this long. A list of more names than fit
        // takes whole cipher blocks past it; that length is unobserved.
        let len = PLAYER_SEARCH_REQUEST_LEN
            .max((end + SERVER_KEY_FROM_END - CIPHER_SKIP).next_multiple_of(8) + CIPHER_SKIP);
        self.encode_request(len, request_type, client_key, seed, |frame| {
            frame[PLAYER_SEARCH_QUERY_END_OFFSET..PLAYER_SEARCH_QUERY_END_OFFSET + 2]
                .copy_from_slice(&(end as u16).to_le_bytes());
            frame[PLAYER_SEARCH_FLAGS_OFFSET] = PLAYER_SEARCH_FLAGS;
            frame[PLAYER_SEARCH_CONDITION_LEN_OFFSET] = conditions.len() as u8;
            frame[PLAYER_SEARCH_CONDITIONS_OFFSET..names_at].copy_from_slice(&conditions);
            frame[names_at..end].copy_from_slice(&names);
        })
    }

    fn encode_selector_request(
        &mut self,
        selectors: [u32; GROUP_LIST_SELECTOR_COUNT],
        client_key: u32,
        seed: u32,
    ) -> Vec<u8> {
        self.encode_request(
            GROUP_LIST_REQUEST_LEN,
            TCP_GROUP_LIST,
            client_key,
            seed,
            |frame| {
                frame[GROUP_LIST_REQUEST_SIZE_OFFSET..GROUP_LIST_REQUEST_SIZE_OFFSET + 2]
                    .copy_from_slice(&GROUP_LIST_REQUEST_SIZE.to_le_bytes());
                frame[GROUP_LIST_REQUEST_FLAGS_OFFSET] = GROUP_LIST_REQUEST_FLAGS;
                for (i, selector) in selectors.iter().enumerate() {
                    let at = GROUP_LIST_SELECTOR_OFFSET + 4 * i;
                    frame[at..at + 4].copy_from_slice(&selector.to_le_bytes());
                }
            },
        )
    }

    pub fn decrypt_response(&self, frame: &[u8]) -> Result<Vec<u8>, SearchError> {
        let len = frame.len();
        if len < MIN_FRAME_LEN {
            return Err(SearchError::TooShort(len));
        }
        let field = rd_u16(frame, FRAME_LEN_OFFSET);
        if field as usize != len {
            return Err(SearchError::LengthMismatch { field, actual: len });
        }

        let mut body = frame.to_vec();
        let bf_key = md5::md5(&self.key);
        let state = blowfish::State::new(&bf_key);
        cipher_words(&mut body, &state, true);

        let hash = md5::md5(&body[FRAME_HEADER_SIZE..len - HASH_FROM_END]);
        if hash != body[len - HASH_FROM_END..len - HASH_FROM_END + INTEGRITY_HASH_SIZE] {
            return Err(SearchError::BadHash);
        }
        let magic = rd_u32(&body, MAGIC_OFFSET);
        if magic != MAGIC_IXFF {
            return Err(SearchError::BadMagic(magic));
        }
        let echoed = rd_u32(&body, len - TRAILER_KEY_SIZE);
        let client_key = rd_u32(&self.key, CLIENT_KEY_SPLICE);
        if echoed != client_key {
            return Err(SearchError::KeyEchoMismatch {
                got: echoed,
                want: client_key,
            });
        }
        Ok(body)
    }
}

/// The item ctor overwrites StackAmount for `stackSize == 1` items
/// (vendor/server/src/search/data_loader.cpp GetAHItemsToCategory).
pub const AH_NOT_STACKABLE: u32 = u32::MAX;

/// Open-listing COUNTS, not prices — the retail catalog's bracketed `[N]`
/// stock numbers (data_loader.cpp GetAHItemsToCategory:
/// SingleAmount = COUNT(*)-SUM(stack), StackAmount = SUM(stack) over
/// unsold rows). Prices appear only in sale history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AhListing {
    pub item_id: u16,
    /// Singles currently up for sale; 0 = none listed
    pub singles_for_sale: u32,
    /// Stacks currently up for sale; `None` = item is not stackable
    pub stacks_for_sale: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AhListPage {
    pub total_count: u16,
    pub listings: Vec<AhListing>,
    pub is_final: bool,
}

pub fn parse_ah_list(body: &[u8]) -> Result<AhListPage, SearchError> {
    if body.len() < AH_LIST_ITEMS_OFFSET {
        return Err(SearchError::TooShort(body.len()));
    }
    let got = body[RESPONSE_TYPE_OFFSET];
    if got != AH_LIST_RESPONSE_TYPE {
        return Err(SearchError::UnexpectedType {
            got,
            want: AH_LIST_RESPONSE_TYPE,
        });
    }
    let body_size = rd_u16(body, RESPONSE_BODY_SIZE_OFFSET);
    let items_bytes = (body_size as usize)
        .checked_sub(AH_LIST_ITEMS_OFFSET)
        .ok_or(SearchError::BadBodySize {
            field: body_size,
            actual: body.len(),
        })?;
    let count = items_bytes / AH_LIST_ITEM_SIZE;
    if !items_bytes.is_multiple_of(AH_LIST_ITEM_SIZE)
        || AH_LIST_ITEMS_OFFSET + count * AH_LIST_ITEM_SIZE > body.len()
    {
        return Err(SearchError::BadBodySize {
            field: body_size,
            actual: body.len(),
        });
    }
    let listings = (0..count)
        .map(|i| {
            let off = AH_LIST_ITEMS_OFFSET + AH_LIST_ITEM_SIZE * i;
            let stacks = rd_u32(body, off + 6);
            AhListing {
                item_id: rd_u16(body, off),
                singles_for_sale: rd_u32(body, off + 2),
                stacks_for_sale: (stacks != AH_NOT_STACKABLE).then_some(stacks),
            }
        })
        .collect();
    Ok(AhListPage {
        total_count: rd_u16(body, AH_LIST_TOTAL_COUNT_OFFSET),
        listings,
        is_final: body[RESPONSE_FLAGS_OFFSET] & RESPONSE_FINAL_FLAG != 0,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AhSale {
    pub price: u32,
    /// Unix timestamp (vendor/server/src/search/data_loader.cpp `sell_date` → `ahHistory::Data`)
    pub sell_date: u32,
    pub seller: String,
    pub buyer: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AhHistory {
    pub item_id: u16,
    /// Count of open listings of the requested form (single vs stack), not a
    /// price (auction_history.cpp ctor takes GetAHItemFromItemID's
    /// Single/StackAmount; the not-stackable override does not apply here)
    pub open_listings: u32,
    pub category: u16,
    pub sales: Vec<AhSale>,
}

fn name_field(body: &[u8], off: usize) -> String {
    let raw = &body[off..off + AH_HISTORY_NAME_FIELD_SIZE];
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    String::from_utf8_lossy(&raw[..end]).into_owned()
}

pub fn parse_ah_history(body: &[u8]) -> Result<AhHistory, SearchError> {
    if body.len() < AH_HISTORY_ROWS_OFFSET {
        return Err(SearchError::TooShort(body.len()));
    }
    let got = body[RESPONSE_TYPE_OFFSET];
    if got != AH_HISTORY_RESPONSE_TYPE {
        return Err(SearchError::UnexpectedType {
            got,
            want: AH_HISTORY_RESPONSE_TYPE,
        });
    }
    let body_size = rd_u16(body, RESPONSE_BODY_SIZE_OFFSET);
    // vendor/server/src/search/packets/auction_history.cpp CAHHistoryPacket::AddItem — the size field is
    // only written once a row is added; a zero-sale response leaves it 0.
    let rows_bytes = (body_size as usize).saturating_sub(AH_HISTORY_ROWS_OFFSET);
    let count = rows_bytes / AH_HISTORY_ROW_SIZE;
    if !rows_bytes.is_multiple_of(AH_HISTORY_ROW_SIZE)
        || count > AH_HISTORY_MAX_ROWS
        || AH_HISTORY_ROWS_OFFSET + count * AH_HISTORY_ROW_SIZE > body.len()
    {
        return Err(SearchError::BadBodySize {
            field: body_size,
            actual: body.len(),
        });
    }
    let sales = (0..count)
        .map(|i| {
            let off = AH_HISTORY_ROWS_OFFSET + AH_HISTORY_ROW_SIZE * i;
            AhSale {
                price: rd_u32(body, off),
                sell_date: rd_u32(body, off + 4),
                seller: name_field(body, off + AH_HISTORY_ROW_SELLER_OFFSET),
                buyer: name_field(body, off + AH_HISTORY_ROW_BUYER_OFFSET),
            }
        })
        .collect();
    Ok(AhHistory {
        item_id: rd_u16(body, AH_HISTORY_ITEM_OFFSET),
        open_listings: rd_u32(body, AH_HISTORY_OPEN_LISTINGS_OFFSET),
        category: rd_u16(body, AH_HISTORY_CATEGORY_OFFSET),
        sales,
    })
}

/// A main/sub pair, used for jobs and for levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MainSub {
    pub main: u8,
    pub sub: u8,
}

/// One player entry of a search-server player list. Fields the entry does
/// not carry stay `None` or zero; an anonymous player has no nation, jobs,
/// levels, race or rank.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SearchPlayer {
    pub name: String,
    pub id: Option<u32>,
    pub zone: Option<u16>,
    pub nation: Option<u8>,
    pub jobs: Option<MainSub>,
    pub levels: Option<MainSub>,
    pub race: Option<u8>,
    pub rank: Option<u8>,
    /// [`player_flag`] bits.
    pub flags1: u16,
    pub flags2: u32,
    pub comment_type: Option<u32>,
    pub languages: u16,
    /// Linkshell ranks and ids of the entry; present in linkshell answers.
    pub linkshells: Option<LinkshellMembership>,
}

/// The tag-0x0D field of a player entry: one rank and one id for each of the
/// player's three linkshell slots. An empty slot carries zero.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LinkshellMembership {
    pub ranks: [u8; 3],
    pub ids: [u32; 3],
}

impl SearchPlayer {
    /// The type of the player's search comment, or `None` without a comment.
    pub fn comment(&self) -> Option<u32> {
        self.comment_type
            .filter(|_| self.has_flag(player_flag::HAS_COMMENT))
    }

    pub fn has_flag(&self, flag: u16) -> bool {
        self.flags1 & flag != 0
    }

    /// The entry's rank in linkshell `shell_id`: 1 Linkshell, 2 Pearlsack, 3 Linkpearl.
    /// `None` when the entry carries no rank for that shell.
    pub fn linkshell_rank(&self, shell_id: u32) -> Option<u8> {
        let membership = self.linkshells?;
        let slot = membership.ids.iter().position(|id| *id == shell_id)?;
        Some(membership.ranks[slot]).filter(|rank| *rank != 0)
    }
}

/// A TCP_GROUP_LIST answer: the party's players in server order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupListPage {
    pub players: Vec<SearchPlayer>,
}

/// MSB-first reader over one entry's packed fields.
struct BitReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl BitReader<'_> {
    fn remaining(&self) -> usize {
        self.bytes.len() * 8 - self.pos
    }

    fn rest_is_zero(&self) -> bool {
        (self.pos..self.bytes.len() * 8).all(|bit| self.bytes[bit / 8] & (0x80 >> (bit % 8)) == 0)
    }

    fn read(&mut self, width: usize) -> Option<u32> {
        if width > self.remaining() {
            return None;
        }
        let mut value = 0u32;
        for _ in 0..width {
            let bit = self.bytes[self.pos / 8] >> (7 - self.pos % 8) & 1;
            value = value << 1 | bit as u32;
            self.pos += 1;
        }
        Some(value)
    }
}

/// Decode one entry's fields. The entry ends at its last field; up to seven
/// zero bits pad it to a byte, and a name field never fits in that space.
fn parse_search_player(fields: &[u8], offset: usize) -> Result<SearchPlayer, SearchError> {
    let bad = |reason| SearchError::BadPlayerEntry { offset, reason };
    let mut r = BitReader {
        bytes: fields,
        pos: 0,
    };
    let mut p = SearchPlayer::default();
    while !(r.remaining() < 8 && r.rest_is_zero()) {
        let tag = r.read(5).ok_or_else(|| bad("truncated tag"))? as u8;
        let mut read = |width| r.read(width).ok_or_else(|| bad("truncated field"));
        match tag {
            player_tag::NAME => {
                let len = read(4)? as usize;
                let mut name = String::with_capacity(len);
                for _ in 0..len {
                    name.push(char::from(read(7)? as u8));
                }
                p.name = name;
            }
            player_tag::AREA => p.zone = Some(read(10)? as u16),
            player_tag::NATION => p.nation = Some(read(2)? as u8),
            player_tag::JOB => {
                let main = read(5)? as u8;
                p.jobs = Some(MainSub {
                    main,
                    sub: read(5)? as u8,
                });
            }
            player_tag::LEVEL => {
                let main = read(8)? as u8;
                p.levels = Some(MainSub {
                    main,
                    sub: read(8)? as u8,
                });
            }
            player_tag::RACE => p.race = Some(read(4)? as u8),
            player_tag::FLAGS1 => p.flags1 = read(16)? as u16,
            player_tag::ID => p.id = Some(read(20)?),
            player_tag::LINKSHELLS => {
                let mut membership = LinkshellMembership::default();
                for rank in &mut membership.ranks {
                    *rank = read(8)? as u8;
                }
                for id in &mut membership.ids {
                    *id = read(32)?;
                }
                p.linkshells = Some(membership);
            }
            player_tag::UNKNOWN_0E => {
                read(32)?;
            }
            player_tag::RANK => p.rank = Some(read(8)? as u8),
            player_tag::COMMENT => p.comment_type = Some(read(32)?),
            player_tag::FLAGS2 => p.flags2 = read(32)?,
            player_tag::LANGUAGE => p.languages = read(16)? as u16,
            _ => return Err(bad("unknown field tag")),
        }
    }
    Ok(p)
}

/// Parse a decrypted TCP_GROUP_LIST response body: a count, then one entry
/// per player, each a length byte followed by its packed fields.
pub fn parse_group_list(body: &[u8]) -> Result<GroupListPage, SearchError> {
    if body.len() < MIN_FRAME_LEN {
        return Err(SearchError::TooShort(body.len()));
    }
    let got = body[RESPONSE_TYPE_OFFSET];
    if got != GROUP_LIST_RESPONSE_TYPE {
        return Err(SearchError::UnexpectedType {
            got,
            want: GROUP_LIST_RESPONSE_TYPE,
        });
    }
    let body_size = rd_u16(body, RESPONSE_BODY_SIZE_OFFSET);
    let entries_end = body_size as usize;
    if entries_end < GROUP_LIST_ENTRIES_OFFSET || entries_end > body.len() - HASH_FROM_END {
        return Err(SearchError::BadBodySize {
            field: body_size,
            actual: body.len(),
        });
    }
    let count = body[GROUP_LIST_COUNT_OFFSET] as usize;
    let mut players = Vec::with_capacity(count);
    let mut off = GROUP_LIST_ENTRIES_OFFSET;
    while players.len() < count {
        let start = off + 1;
        let end = start + *body.get(off).unwrap_or(&0) as usize;
        if off >= entries_end || end > entries_end {
            return Err(SearchError::BadPlayerEntry {
                offset: off,
                reason: "entry runs past the body",
            });
        }
        players.push(parse_search_player(&body[start..end], off)?);
        off = end;
    }
    Ok(GroupListPage { players })
}

/// One frame of a linkshell answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerListFrame {
    pub players: Vec<SearchPlayer>,
    /// The server marks its last frame; later frames of the same answer follow otherwise.
    pub is_final: bool,
}

/// Parse a decrypted player-list frame by scanning its length-prefixed
/// entries to the body end. A linkshell answer can span several frames, and
/// the count at 0x0E covers all of them, so the count is not used here.
pub fn parse_player_list_frame(body: &[u8]) -> Result<PlayerListFrame, SearchError> {
    Ok(PlayerListFrame {
        players: scan_player_entries(body, GROUP_LIST_RESPONSE_TYPE)?,
        is_final: body[RESPONSE_FLAGS_OFFSET] & RESPONSE_FINAL_FLAG != 0,
    })
}

/// The end of a decrypted body of type `want` whose fields reach `min_end`.
fn checked_body_end(body: &[u8], want: u8, min_end: usize) -> Result<usize, SearchError> {
    if body.len() < MIN_FRAME_LEN {
        return Err(SearchError::TooShort(body.len()));
    }
    let got = body[RESPONSE_TYPE_OFFSET];
    if got != want {
        return Err(SearchError::UnexpectedType { got, want });
    }
    let field = rd_u16(body, RESPONSE_BODY_SIZE_OFFSET);
    let end = usize::from(field);
    if end < min_end || end > body.len() - HASH_FROM_END {
        return Err(SearchError::BadBodySize {
            field,
            actual: body.len(),
        });
    }
    Ok(end)
}

/// The entries of a decrypted player-list body of type `want`: each a length
/// byte and its packed fields, from 0x18 to the body end at 0x08. Group-list
/// and player-search answers share this layout.
fn scan_player_entries(body: &[u8], want: u8) -> Result<Vec<SearchPlayer>, SearchError> {
    let entries_end = checked_body_end(body, want, GROUP_LIST_ENTRIES_OFFSET)?;
    let mut players = Vec::new();
    let mut off = GROUP_LIST_ENTRIES_OFFSET;
    while off < entries_end {
        let start = off + 1;
        let end = start + body[off] as usize;
        if end > entries_end {
            return Err(SearchError::BadPlayerEntry {
                offset: off,
                reason: "entry runs past the body",
            });
        }
        players.push(parse_search_player(&body[start..end], off)?);
        off = end;
    }
    Ok(players)
}

/// Job, level and name conditions of a player search, as
/// `/sea <job> <min>-<max> <name>` sends them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayerSearchFilter {
    /// A job id: 1 WAR through 22 RUN. Ids 1, 3 and 20 were captured.
    pub job: Option<u8>,
    /// The level range as typed. A reversed range is sent as typed: the
    /// reference sent 60-50 unchanged and the server answered it.
    pub levels: Option<(u8, u8)>,
    /// A player name or the start of one, as typed.
    pub name: Option<String>,
}

/// One criterion of a Search row, asked of the current area. The encodings come
/// from the captures in
/// docs/menu-observations-party-search-concierge-gamepad-implement-084c-w261-20261225.json.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SearchCriterion {
    /// The nation, as its row index: San d'Oria, Bastok, Windurst. Only
    /// Windurst was captured.
    Country(u8),
    /// The race, as its row index from Hume to Galka. Only Elvaan was captured.
    Race(u8),
    /// The master level range, minimum first.
    MasterLevels(u8, u8),
    /// One mission rank, sent as both ends of the range.
    Rank(u8),
    Request,
    /// The Unity leader id, 1 through 11.
    Unity(u8),
    /// The id of the linkshell equipped in the first slot.
    Linkshell(u32),
    /// The id of the linkshell equipped in the second slot.
    Linkshell2(u32),
    /// Monstrosity's Current Area. Its other two rows are
    /// [`PlayerSearchRequest::MonstrosityRegion`] and
    /// [`PlayerSearchRequest::MonstrosityAllAreas`].
    Monstrosity,
    /// A comment category.
    Comment(crate::map::search_comment::Genre),
}

/// The player searches whose conditions the reference was observed to send.
/// Other criteria are not encoded until their requests are captured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerSearchRequest {
    /// Players in one zone, with optional job, level and name conditions:
    /// `/search`, `/sea` and their words, and a zone row of
    /// the Search area list. The captures hold zones up to 232. The zone
    /// field is ten bits wide; an id above 255 is unobserved.
    Area {
        zone: u16,
        filter: PlayerSearchFilter,
    },
    /// Players in every known area: `/sea all` and its job, level and name
    /// words.
    World(PlayerSearchFilter),
    /// The players of one zone who match a Search row's criterion.
    Criterion {
        zone: u16,
        criterion: SearchCriterion,
    },
    /// Players in every known area as the Search area list's All Areas row
    /// asks: the query header with no end tag.
    WorldMenu,
    /// Monstrosity's Current Region: the region's zones, then the Monstrosity
    /// condition
    /// (docs/ui-reference-frames-for-open-questions-implement-084c-w302-20261225.json).
    MonstrosityRegion(Vec<u16>),
    /// Monstrosity's All Areas: the Monstrosity condition with no area and no
    /// end tag, from the same record.
    MonstrosityAllAreas,
    /// The players called `name` in every known area, as the Link menu's
    /// Search row asks. The query is its own request type with one name
    /// condition and no end tag (`testdata/search/player_search_link_name.hex`).
    /// Only the one captured name length range of an FFXI name is encoded.
    Name(String),
    /// Players in a list of zones with no other condition: Current Region.
    /// The reference listed every zone of the player's region, in the reverse
    /// of the order the region's zone list draws them.
    Zones(Vec<u16>),
    /// The players of a list of zones who are seeking a party or are in
    /// auto-party: Party > Find Member, sent for the zones of the player's
    /// region (`testdata/search/player_search_find_member.hex`).
    Seekers(Vec<u16>),
    /// The players the search server flags as muted: `/mutelist`. The query is
    /// the World request with one flags2 condition and no end tag
    /// (`testdata/search/player_search_mute_list.hex`).
    MuteList,
    /// The players whose requests to join are held, by name: View Request and
    /// `/recruitlist`. A count and the names follow the conditions
    /// (`testdata/search/player_search_request_list.hex`). An empty list is
    /// sent too, and its answer has no rows.
    RequestList(Vec<String>),
    /// Several conditions in one query, as a refine choice sends the last
    /// query's with its own.
    Combined(Box<SearchConditionSet>),
}

impl PlayerSearchRequest {
    /// The area request for `zone` with no conditions, or `None` for a zone
    /// id the ten-bit field cannot hold.
    pub fn area(zone: u16) -> Option<Self> {
        Self::area_filtered(zone, PlayerSearchFilter::default())
    }

    /// The area request for `zone` with `filter`.
    pub fn area_filtered(zone: u16, filter: PlayerSearchFilter) -> Option<Self> {
        (zone < ZONE_FIELD_LIMIT).then_some(Self::Area { zone, filter })
    }

    /// The request for `criterion` in `zone`, or `None` for a zone id the
    /// field cannot hold.
    pub fn criterion(zone: u16, criterion: SearchCriterion) -> Option<Self> {
        (zone < ZONE_FIELD_LIMIT).then_some(Self::Criterion { zone, criterion })
    }

    /// The request for `set`, or `None` for a zone id the field cannot hold.
    pub fn combined(set: SearchConditionSet) -> Option<Self> {
        let fits = match &set.reach {
            SearchReach::Zone(zone) => *zone < ZONE_FIELD_LIMIT,
            SearchReach::Zones(zones) => zones.iter().all(|zone| *zone < ZONE_FIELD_LIMIT),
            SearchReach::Everywhere => true,
        };
        fits.then(|| Self::Combined(Box::new(set)))
    }

    /// True when the query fits the fixed 76-byte frame every capture used.
    /// A longer query, such as a region of sixteen zones, has no observed
    /// frame.
    pub fn fits_frame(&self) -> bool {
        self.wire().1.len() <= PLAYER_SEARCH_MAX_CONDITIONS
    }

    /// The bytes a query for held requests appends to its conditions.
    fn name_list(&self) -> Vec<u8> {
        let names = match self {
            Self::RequestList(names) => Some(names),
            Self::Combined(set) => set.held_requests.as_ref(),
            _ => None,
        };
        let Some(names) = names else {
            return Vec::new();
        };
        let names = &names[..names.len().min(REQUEST_LIST_MAX)];
        let mut bytes = (names.len() as u16).to_le_bytes().to_vec();
        for name in names {
            let mut field = [0u8; REQUEST_LIST_NAME_LEN];
            // The last byte stays zero.
            for (slot, byte) in field[..REQUEST_LIST_NAME_LEN - 1]
                .iter_mut()
                .zip(name.bytes())
            {
                *slot = byte;
            }
            bytes.extend(field);
        }
        bytes
    }

    /// The request type and the condition bytes, as captured.
    fn wire(&self) -> (u8, Vec<u8>) {
        match self {
            Self::Area { zone, filter } => {
                let mut bits = ConditionBits::filtered(filter);
                bits.entry(condition_tag::AREA, 10, u32::from(*zone));
                (TCP_SEARCH, bits.finish())
            }
            Self::World(filter) => (TCP_SEARCH_ALL, ConditionBits::filtered(filter).finish()),
            Self::Criterion { zone, criterion } => {
                (TCP_SEARCH, ConditionBits::criterion(*zone, *criterion))
            }
            Self::WorldMenu => (TCP_SEARCH_ALL, ConditionBits::new().into_header()),
            Self::MonstrosityRegion(zones) => {
                let mut bits = ConditionBits::new();
                for zone in zones {
                    bits.entry(condition_tag::AREA, 10, u32::from(*zone));
                }
                bits.push(condition_tag::END, 7);
                bits.flags2(0, MONSTROSITY_SEARCH_FLAG);
                (TCP_SEARCH_ALL, bits.into_header())
            }
            Self::MonstrosityAllAreas => {
                let mut bits = ConditionBits::new();
                bits.flags2(0, MONSTROSITY_SEARCH_FLAG);
                (TCP_SEARCH_ALL, bits.into_header())
            }
            Self::MuteList => {
                let mut bits = ConditionBits::new();
                bits.flags2(0, MUTED_SEARCH_FLAG);
                (TCP_SEARCH_ALL, bits.into_header())
            }
            Self::RequestList(_) => {
                let mut bits = ConditionBits::new();
                bits.push(condition_tag::REQUEST_LIST, 5);
                (TCP_SEARCH_ALL, bits.into_header())
            }
            Self::Name(name) => {
                let mut bits = ConditionBits::empty();
                bits.name(name);
                (PLAYER_SEARCH_NAME_TYPE, bits.into_header())
            }
            Self::Zones(zones) => {
                let mut bits = ConditionBits::new();
                for zone in zones {
                    bits.entry(condition_tag::AREA, 10, u32::from(*zone));
                }
                (TCP_SEARCH_ALL, bits.finish())
            }
            Self::Seekers(zones) => {
                let mut bits = ConditionBits::new();
                for zone in zones {
                    bits.entry(condition_tag::AREA, 10, u32::from(*zone));
                }
                // The flags condition follows the area list's end tag.
                bits.push(condition_tag::END, 7);
                let flags = player_flag::SEEKING_PARTY | player_flag::AUTO_PARTY;
                bits.flags2(flags, u32::from(flags));
                (TCP_SEARCH_ALL, bits.into_header())
            }
            Self::Combined(set) => (set.request_type(), set.condition_bytes()),
        }
    }
}

/// Where a combined search looks.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SearchReach {
    /// One zone, sent as the current-area request.
    Zone(u16),
    /// A region's zones.
    Zones(Vec<u16>),
    #[default]
    Everywhere,
}

/// Every condition of one player search. The entry order and encodings are the
/// ones recorded in
/// docs/search-refine-request-bytes-reference-implement-084c-w484-20261225.json.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SearchConditionSet {
    pub reach: SearchReach,
    /// A query that names no zone still ends its condition list, as `/sea all`
    /// does. A query with zones always ends it.
    pub end_tag: bool,
    pub name: Option<String>,
    pub levels: Option<(u8, u8)>,
    pub master_levels: Option<(u8, u8)>,
    pub job: Option<u8>,
    pub race: Option<u8>,
    pub country: Option<u8>,
    /// The mask of the search-flags condition.
    pub flags_mask: u16,
    /// The player flags the search asks for.
    pub flags: u32,
    pub rank: Option<u8>,
    pub linkshell: Option<u32>,
    pub linkshell2: Option<u32>,
    pub comment: Option<crate::map::search_comment::Genre>,
    /// The names of the held requests, for a query of the View Request list.
    pub held_requests: Option<Vec<String>>,
}

impl SearchConditionSet {
    /// Adds `criterion`, replacing an earlier value of the same condition.
    pub fn add(&mut self, criterion: SearchCriterion) {
        match criterion {
            SearchCriterion::Country(nation) => self.country = Some(nation),
            SearchCriterion::Race(race) => self.race = Some(race),
            SearchCriterion::MasterLevels(min, max) => self.set_master_levels((min, max)),
            SearchCriterion::Rank(rank) => self.rank = Some(rank),
            SearchCriterion::Request => self.flags |= REQUEST_SEARCH_FLAG,
            SearchCriterion::Unity(leader) => {
                self.flags =
                    (self.flags & !UNITY_SEARCH_MASK) | (u32::from(leader) << UNITY_SEARCH_SHIFT);
            }
            SearchCriterion::Monstrosity => self.flags |= MONSTROSITY_SEARCH_FLAG,
            SearchCriterion::Linkshell(id) => self.linkshell = Some(id),
            SearchCriterion::Linkshell2(id) => self.linkshell2 = Some(id),
            SearchCriterion::Comment(genre) => self.comment = Some(genre),
        }
    }

    /// Level and master level share one range: with both conditions present,
    /// each carries the range set last.
    pub fn set_levels(&mut self, range: (u8, u8)) {
        self.levels = Some(range);
        if self.master_levels.is_some() {
            self.master_levels = Some(range);
        }
    }

    /// As [`Self::set_levels`], for the master level.
    pub fn set_master_levels(&mut self, range: (u8, u8)) {
        self.master_levels = Some(range);
        if self.levels.is_some() {
            self.levels = Some(range);
        }
    }

    /// Keeps only the players the server flags as muted.
    pub fn ask_muted(&mut self) {
        self.flags |= MUTED_SEARCH_FLAG;
    }

    pub fn asks_muted(&self) -> bool {
        self.flags & MUTED_SEARCH_FLAG != 0
    }

    /// Keeps only the players seeking a party or in auto-party.
    pub fn ask_seekers(&mut self) {
        self.flags_mask |= SEEKER_FLAGS;
        self.flags |= u32::from(SEEKER_FLAGS);
    }

    pub fn asks_seekers(&self) -> bool {
        self.flags_mask & SEEKER_FLAGS != 0
    }

    fn request_type(&self) -> u8 {
        let name_alone = self.name.is_some()
            && *self
                == Self {
                    name: self.name.clone(),
                    ..Self::default()
                };
        match self.reach {
            SearchReach::Zone(_) => TCP_SEARCH,
            _ if name_alone => PLAYER_SEARCH_NAME_TYPE,
            _ => TCP_SEARCH_ALL,
        }
    }

    fn condition_bytes(&self) -> Vec<u8> {
        let mut bits = ConditionBits::empty();
        match &self.name {
            Some(name) => bits.name(name),
            None => bits.push(0, 7),
        }
        if let Some(range) = self.levels {
            bits.range(condition_tag::LEVELS, range);
        }
        if let Some(range) = self.master_levels {
            bits.range(condition_tag::MASTER_LEVELS, range);
        }
        if let Some(job) = self.job {
            bits.entry(condition_tag::JOB, 5, u32::from(job));
        }
        if let Some(race) = self.race {
            bits.entry(condition_tag::RACE, 4, u32::from(race));
        }
        if let Some(nation) = self.country {
            bits.entry(condition_tag::NATION, 2, u32::from(nation));
        }
        let zones = match &self.reach {
            SearchReach::Zone(zone) => std::slice::from_ref(zone),
            SearchReach::Zones(zones) => zones.as_slice(),
            SearchReach::Everywhere => &[],
        };
        for zone in zones {
            bits.entry(condition_tag::AREA, 10, u32::from(*zone));
        }
        if self.end_tag || !zones.is_empty() {
            bits.push(condition_tag::END, 7);
        }
        // The search-flags condition is split: its mask comes before the rank
        // and linkshell fields, its value after them.
        let flagged = self.flags != 0 || self.flags_mask != 0;
        if flagged {
            bits.entry(condition_tag::FLAGS2, 16, u32::from(self.flags_mask));
        }
        if let Some(rank) = self.rank {
            bits.range(condition_tag::RANK, (rank, rank));
        }
        if let Some(id) = self.linkshell {
            bits.push(condition_tag::LINKSHELL, 5);
            bits.push(id, 32);
        }
        if let Some(id) = self.linkshell2 {
            bits.push(condition_tag::LINKSHELL_2, 5);
            bits.push(id, 32);
        }
        if let Some(genre) = self.comment {
            bits.push(condition_tag::COMMENT, 5);
            bits.push(comment_category(genre), 32);
        }
        if flagged {
            bits.push(u32::from(player_tag::FLAGS2), 5);
            bits.push(self.flags, 32);
        }
        if self.held_requests.is_some() {
            bits.push(condition_tag::REQUEST_LIST, 5);
        }
        bits.into_header()
    }
}

/// The 32-bit comment category of `genre`.
fn comment_category(genre: crate::map::search_comment::Genre) -> u32 {
    (genre.index() as u32 + 1) << 4
}

/// TCP_ID_LIST: the search server answers with the listed characters.
/// The layout is the one `vendor/server` reads: a u16 count at 0x10, then
/// that many u32 character ids from 0x12. LSB takes at most
/// [`ID_LIST_MAX`] ids.
pub const ID_LIST_REQUEST_TYPE: u8 = 0x01;
pub const ID_LIST_COUNT_OFFSET: usize = 0x10;
pub const ID_LIST_IDS_OFFSET: usize = 0x12;
pub const ID_LIST_MAX: usize = 20;

/// The name field of a [`PlayerSearchRequest::RequestList`].
const REQUEST_LIST_NAME_LEN: usize = 16;
/// The most names LSB reads (vendor/server/src/search/search_handler.cpp).
pub const REQUEST_LIST_MAX: usize = 64;

/// The search comment request and answer
/// (`testdata/search/player_comment.hex`).
pub const PLAYER_COMMENT_REQUEST_TYPE: u8 = 0x08;
pub const PLAYER_COMMENT_REQUEST_ID_OFFSET: usize = 0x10;
pub const PLAYER_COMMENT_RESPONSE_TYPE: u8 = 0x80 | PLAYER_COMMENT_REQUEST_TYPE;
pub const PLAYER_COMMENT_ID_OFFSET: usize = 0x18;
pub const PLAYER_COMMENT_LEN_OFFSET: usize = 0x1C;
pub const PLAYER_COMMENT_TEXT_OFFSET: usize = 0x1E;
/// Bytes in one line of the space-padded text.
const PLAYER_COMMENT_LINE_LEN: usize = 40;
const PLAYER_COMMENT_LINES: usize = 3;

/// Zone ids the ten-bit area field of a query can hold.
const ZONE_FIELD_LIMIT: u16 = 1 << 10;

/// Condition tags of a player-search query, 7 bits each.
mod condition_tag {
    /// A 5-bit length and the name in 7-bit characters.
    pub const NAME: u32 = 1;
    pub const AREA: u32 = 5;
    pub const JOB: u32 = 13;
    pub const LEVELS: u32 = 17;
    /// A search-flags condition: a zero word, a player field tag and a mask.
    pub const FLAGS2: u32 = 25;
    /// The held-requests condition, five bits wide with no value.
    pub const REQUEST_LIST: u32 = 24;
    /// Ends every query. A bare world query is the header and this tag.
    pub const END: u32 = 4;
    /// A two-bit nation.
    pub const NATION: u32 = 9;
    /// A four-bit race.
    pub const RACE: u32 = 21;
    /// An eight-bit minimum and maximum master level.
    pub const MASTER_LEVELS: u32 = 29;
    /// An eight-bit minimum and maximum mission rank.
    pub const RANK: u32 = 65;
    /// A 32-bit linkshell id. Its tag is five bits wide.
    pub const LINKSHELL: u32 = 11;
    /// The second slot's 32-bit linkshell id. Its tag is five bits wide.
    pub const LINKSHELL_2: u32 = 19;
    /// A 32-bit comment category. Its tag is five bits wide.
    pub const COMMENT: u32 = 17;
}

// The flags2 words of the Request and Monstrosity rows, and the bit a Unity
// leader id starts at.
const REQUEST_SEARCH_FLAG: u32 = 0x1000_0000;
const MONSTROSITY_SEARCH_FLAG: u32 = 0x0030_0000;
const UNITY_SEARCH_SHIFT: u32 = 22;
/// The four bits a Unity leader id takes.
const UNITY_SEARCH_MASK: u32 = 0xF << UNITY_SEARCH_SHIFT;
/// The player flags Find Member asks for.
const SEEKER_FLAGS: u16 = player_flag::SEEKING_PARTY | player_flag::AUTO_PARTY;

/// The condition bits of a player-search query, most significant bit first:
/// a name entry or seven zero bits, then entries of a 7-bit tag and a
/// tag-specific value, then the end tag, zero-padded to a byte. Observed entry
/// order is name, levels, job, then areas. [`SearchConditionSet`] carries the
/// order of a query with every kind of condition.
struct ConditionBits {
    bytes: Vec<u8>,
    used: usize,
}

impl ConditionBits {
    fn new() -> Self {
        let mut bits = Self {
            bytes: Vec::new(),
            used: 0,
        };
        bits.push(0, 7);
        bits
    }

    /// The query up to its area entries: the name, or the seven zero bits
    /// sent without one, then the levels and the job.
    fn filtered(filter: &PlayerSearchFilter) -> Self {
        let mut bits = Self::empty();
        match &filter.name {
            Some(name) => bits.name(name),
            None => bits.push(0, 7),
        }
        if let Some((min, max)) = filter.levels {
            bits.entry(
                condition_tag::LEVELS,
                16,
                u32::from(min) << 8 | u32::from(max),
            );
        }
        if let Some(job) = filter.job {
            bits.entry(condition_tag::JOB, 5, u32::from(job));
        }
        bits
    }

    /// A criterion search's query: nation, race and master level come before
    /// the area, and the other criteria follow the area's end tag.
    fn criterion(zone: u16, criterion: SearchCriterion) -> Vec<u8> {
        let mut bits = Self::new();
        match criterion {
            SearchCriterion::Country(nation) => {
                bits.entry(condition_tag::NATION, 2, u32::from(nation));
            }
            SearchCriterion::Race(race) => {
                bits.entry(condition_tag::RACE, 4, u32::from(race));
            }
            SearchCriterion::MasterLevels(min, max) => {
                bits.entry(
                    condition_tag::MASTER_LEVELS,
                    16,
                    u32::from(min) << 8 | u32::from(max),
                );
            }
            _ => {}
        }
        bits.entry(condition_tag::AREA, 10, u32::from(zone));
        bits.push(condition_tag::END, 7);
        match criterion {
            SearchCriterion::Country(_)
            | SearchCriterion::Race(_)
            | SearchCriterion::MasterLevels(..) => {}
            SearchCriterion::Rank(rank) => {
                bits.entry(
                    condition_tag::RANK,
                    16,
                    u32::from(rank) << 8 | u32::from(rank),
                );
            }
            SearchCriterion::Request => bits.flags2(0, REQUEST_SEARCH_FLAG),
            SearchCriterion::Unity(leader) => {
                bits.flags2(0, u32::from(leader) << UNITY_SEARCH_SHIFT);
            }
            SearchCriterion::Monstrosity => bits.flags2(0, MONSTROSITY_SEARCH_FLAG),
            SearchCriterion::Linkshell(shell_id) => {
                bits.push(condition_tag::LINKSHELL, 5);
                bits.push(shell_id, 32);
            }
            SearchCriterion::Linkshell2(shell_id) => {
                bits.push(condition_tag::LINKSHELL_2, 5);
                bits.push(shell_id, 32);
            }
            SearchCriterion::Comment(genre) => {
                bits.push(condition_tag::COMMENT, 5);
                bits.push(comment_category(genre), 32);
            }
        }
        bits.into_header()
    }

    /// The search-flags condition with its mask, then the player's flags2 word.
    fn flags2(&mut self, mask: u16, value: u32) {
        self.entry(condition_tag::FLAGS2, 16, u32::from(mask));
        self.push(u32::from(player_tag::FLAGS2), 5);
        self.push(value, 32);
    }

    fn name(&mut self, name: &str) {
        self.push(condition_tag::NAME, 7);
        self.push(name.len() as u32, 5);
        for byte in name.bytes() {
            self.push(u32::from(byte), 7);
        }
    }

    fn empty() -> Self {
        Self {
            bytes: Vec::new(),
            used: 0,
        }
    }

    fn push(&mut self, value: u32, width: usize) {
        for shift in (0..width).rev() {
            if self.used.is_multiple_of(8) {
                self.bytes.push(0);
            }
            let bit = ((value >> shift) & 1) as u8;
            let last = self.bytes.len() - 1;
            self.bytes[last] |= bit << (7 - self.used % 8);
            self.used += 1;
        }
    }

    /// An entry of two eight-bit ends, minimum first.
    fn range(&mut self, tag: u32, (min, max): (u8, u8)) {
        self.entry(tag, 16, u32::from(min) << 8 | u32::from(max));
    }

    fn entry(&mut self, tag: u32, width: usize, value: u32) {
        self.push(tag, 7);
        self.push(value, width);
    }

    fn finish(mut self) -> Vec<u8> {
        self.push(condition_tag::END, 7);
        self.bytes
    }

    /// The header alone, as the All Areas row sends it.
    fn into_header(self) -> Vec<u8> {
        self.bytes
    }
}

/// A player-search answer. `total` is the count the server reports at 0x0E;
/// the log line and the window title use it. Every observed answer came in
/// one final frame whose entries matched the count, so whether a larger
/// answer spans several frames is unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerSearchPage {
    pub total: u16,
    pub players: Vec<SearchPlayer>,
    pub is_final: bool,
}

/// Parse a decrypted player-search answer: the count at 0x0E, then the
/// entries as a group list lays them out.
pub fn parse_player_search(body: &[u8]) -> Result<PlayerSearchPage, SearchError> {
    // An answer with no match writes 0 where the entry region would end, and
    // a count of 0 (captured for /sea war in an empty zone).
    let empty = body.len() >= MIN_FRAME_LEN
        && body[RESPONSE_TYPE_OFFSET] == PLAYER_SEARCH_RESPONSE_TYPE
        && rd_u16(body, RESPONSE_BODY_SIZE_OFFSET) == 0;
    let players = if empty {
        Vec::new()
    } else {
        scan_player_entries(body, PLAYER_SEARCH_RESPONSE_TYPE)?
    };
    Ok(PlayerSearchPage {
        total: rd_u16(body, PLAYER_SEARCH_COUNT_OFFSET),
        players,
        is_final: body[RESPONSE_FLAGS_OFFSET] & RESPONSE_FINAL_FLAG != 0,
    })
}

/// One player's search comment: three lines without their padding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerComment {
    pub id: u32,
    pub lines: [String; PLAYER_COMMENT_LINES],
}

/// Parse a decrypted search comment answer.
pub fn parse_player_comment(body: &[u8]) -> Result<PlayerComment, SearchError> {
    let end = checked_body_end(
        body,
        PLAYER_COMMENT_RESPONSE_TYPE,
        PLAYER_COMMENT_TEXT_OFFSET,
    )?;
    let len = usize::from(rd_u16(body, PLAYER_COMMENT_LEN_OFFSET));
    let text = &body[PLAYER_COMMENT_TEXT_OFFSET..end.min(PLAYER_COMMENT_TEXT_OFFSET + len)];
    let text = &text[..text.iter().position(|b| *b == 0).unwrap_or(text.len())];
    let mut rows = text.chunks(PLAYER_COMMENT_LINE_LEN);
    Ok(PlayerComment {
        id: rd_u32(body, PLAYER_COMMENT_ID_OFFSET),
        lines: std::array::from_fn(|_| {
            crate::text::decode(rows.next().unwrap_or_default())
                .trim_end()
                .to_owned()
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Independent reimplementation of SearchHandler::decrypt/encrypt/validatePacket
    // (vendor/server/src/search/search_handler.cpp SearchHandler::decrypt) so the client-side
    // codec is checked against the server algorithm, not against itself.
    struct LsbServer {
        key: [u8; 24],
    }

    impl LsbServer {
        fn new() -> Self {
            Self {
                key: SEARCH_BASE_KEY,
            }
        }

        fn cipher(&self, frame: &mut [u8], key_bytes: usize, decrypt: bool) {
            let hash = md5::md5(&self.key[..key_bytes]);
            let state = blowfish::State::new(&hash);
            let length = frame.len();
            let mut tmp = (length - 12) / 4;
            tmp -= tmp % 2;
            for i in (0..tmp).step_by(2) {
                let a = 4 * (i + 2);
                let b = 4 * (i + 3);
                let mut xl = u32::from_le_bytes(frame[a..a + 4].try_into().unwrap());
                let mut xr = u32::from_le_bytes(frame[b..b + 4].try_into().unwrap());
                if decrypt {
                    blowfish::decipher(&mut xl, &mut xr, &state.p, &state.s);
                } else {
                    blowfish::encipher(&mut xl, &mut xr, &state.p, &state.s);
                }
                frame[a..a + 4].copy_from_slice(&xl.to_le_bytes());
                frame[b..b + 4].copy_from_slice(&xr.to_le_bytes());
            }
        }

        fn decrypt(&mut self, frame: &mut [u8]) {
            let length = frame.len();
            let trailer: [u8; 4] = frame[length - 4..].try_into().unwrap();
            self.key[16..20].copy_from_slice(&trailer);
            self.cipher(frame, 20, true);
            let word: [u8; 4] = frame[length - 0x18..length - 0x18 + 4].try_into().unwrap();
            self.key[20..24].copy_from_slice(&word);
        }

        fn validate(&self, frame: &[u8]) -> bool {
            let length = frame.len();
            let to_hash = length - 0x08 - 0x10 - 0x04;
            let hash = md5::md5(&frame[8..8 + to_hash]);
            frame[length - 0x14..length - 0x14 + 16] == hash
        }

        fn encrypt(&self, frame: &mut [u8]) {
            let length = frame.len();
            frame[0..2].copy_from_slice(&(length as u16).to_le_bytes());
            frame[4..8].copy_from_slice(&0x46465849u32.to_le_bytes());
            let hash_off = length - 0x18 + 0x04;
            let body_hash = md5::md5(&frame[8..8 + (length - 0x18 - 0x04)]);
            frame[hash_off..hash_off + 16].copy_from_slice(&body_hash);
            self.cipher(frame, 24, false);
            let echo: [u8; 4] = self.key[16..20].try_into().unwrap();
            frame[length - 4..].copy_from_slice(&echo);
        }
    }

    const CLIENT_KEY: u32 = 0xA1B2_C3D4;

    #[test]
    fn ah_list_request_roundtrips_through_lsb_decrypt() {
        let mut client = SearchCrypto::new();
        let mut frame = client.encode_ah_list_request(7, &[SORT_LEVEL_DESC, SORT_NAME], CLIENT_KEY);
        assert_eq!(
            rd_u16(&frame, FRAME_LEN_OFFSET) as usize,
            frame.len(),
            "length field"
        );
        assert!(frame.len() >= MIN_FRAME_LEN);

        let mut server = LsbServer::new();
        server.decrypt(&mut frame);
        assert!(server.validate(&frame), "server-side MD5 validation");

        assert_eq!(frame[REQUEST_TYPE_OFFSET], TCP_AH_REQUEST);
        assert_eq!(frame[AH_LIST_SORT_COUNT_OFFSET], 2);
        assert_eq!(frame[AH_LIST_CATEGORY_OFFSET], 7);
        assert_eq!(rd_u32(&frame, AH_LIST_PARAMS_OFFSET), SORT_LEVEL_DESC);
        assert_eq!(
            rd_u32(&frame, AH_LIST_PARAMS_OFFSET + AH_LIST_PARAM_STRIDE),
            SORT_NAME
        );
        assert_eq!(rd_u32(&frame, MAGIC_OFFSET), MAGIC_IXFF);
        assert_eq!(
            server.key, client.key,
            "key evolution must stay in lockstep"
        );
    }

    /// The follow-up page request differs from the first only in its type byte:
    /// HandleAuctionHouseRequest reads category/sorts from the same offsets for
    /// both (search_handler.cpp SearchHandler::read_func TCP_AH_REQUEST).
    #[test]
    fn ah_list_more_request_repeats_the_body_under_the_more_type() {
        let mut client = SearchCrypto::new();
        let first = client.encode_ah_list_request(18, &[SORT_NAME], CLIENT_KEY);
        let mut more = client.encode_ah_list_more_request(18, &[SORT_NAME], CLIENT_KEY);
        assert_eq!(
            more.len(),
            first.len(),
            "same payload shape, so the same frame length"
        );

        let mut server = LsbServer::new();
        server.decrypt(&mut more);
        assert!(server.validate(&more), "server-side MD5 validation");
        assert_eq!(more[REQUEST_TYPE_OFFSET], TCP_AH_REQUEST_MORE);
        assert_eq!(more[AH_LIST_SORT_COUNT_OFFSET], 1);
        assert_eq!(more[AH_LIST_CATEGORY_OFFSET], 18);
        assert_eq!(rd_u32(&more, AH_LIST_PARAMS_OFFSET), SORT_NAME);
    }

    /// LSB evolves `SearchHandler::key` in place across a connection
    /// (`vendor/server/src/search/search_handler.cpp` `SearchHandler::decrypt`);
    /// splicing a fresh key into a follow-up page made the next response fail
    /// the client-side integrity hash check (`SearchError::BadHash` here;
    /// `.agents/skills/retail-observe/references/auction-house.md`,
    /// "One client key per connection").
    #[test]
    fn repeated_requests_under_one_client_key_hold_key_state_steady() {
        let mut client = SearchCrypto::new();
        let mut server = LsbServer::new();

        let mut first = client.encode_ah_list_request(18, &[], CLIENT_KEY);
        server.decrypt(&mut first);
        assert!(server.validate(&first));
        let after_first = client.key;

        let mut more = client.encode_ah_list_more_request(18, &[], CLIENT_KEY);
        server.decrypt(&mut more);
        assert!(server.validate(&more));
        assert_eq!(
            client.key, after_first,
            "key unchanged across the page pull"
        );
        assert_eq!(server.key, client.key, "and still in lockstep with LSB");
    }

    #[test]
    fn ah_history_request_roundtrips_through_lsb_decrypt() {
        for (stack, want_type) in [(false, TCP_AH_HISTORY_SINGLE), (true, TCP_AH_HISTORY_STACK)] {
            let mut client = SearchCrypto::new();
            let mut frame = client.encode_ah_history_request(4096, stack, CLIENT_KEY);

            let mut server = LsbServer::new();
            server.decrypt(&mut frame);
            assert!(server.validate(&frame));

            assert_eq!(frame[REQUEST_TYPE_OFFSET], want_type);
            assert_eq!(rd_u16(&frame, AH_HISTORY_ITEM_ID_OFFSET), 4096);
            assert_eq!(frame[AH_HISTORY_STACK_OFFSET], stack as u8);
            assert_eq!(server.key, client.key);
        }
    }

    /// The `len-0x18` seed word sits inside the MD5-hashed span — the subtlest
    /// part of the framing (a hash starting after it would still roundtrip).
    #[test]
    fn seed_word_is_inside_hash_coverage() {
        let mut client = SearchCrypto::new();
        let mut frame = client.encode_ah_list_request(1, &[], CLIENT_KEY);
        let seed_off = frame.len() - SERVER_KEY_FROM_END;
        let mut server = LsbServer::new();
        server.decrypt(&mut frame);
        assert!(server.validate(&frame));
        frame[seed_off] ^= 0xFF;
        assert!(!server.validate(&frame));
    }

    #[test]
    fn tampered_request_fails_lsb_validation() {
        let mut client = SearchCrypto::new();
        let mut frame = client.encode_ah_list_request(1, &[], CLIENT_KEY);
        frame[AH_LIST_CATEGORY_OFFSET] ^= 0xFF;
        let mut server = LsbServer::new();
        server.decrypt(&mut frame);
        assert!(!server.validate(&frame));
    }

    // Response body per auction_list.cpp: total size = body-size field + 28
    // (CAHItemsListPacket::GetSize, auction_list.cpp).
    fn build_list_response(
        total: u16,
        offset: usize,
        items: &[(u16, u32, u32)],
        is_final: bool,
    ) -> Vec<u8> {
        assert!(items.len() <= AH_LIST_ITEMS_PER_PACKET);
        let body_size = AH_LIST_ITEMS_OFFSET + AH_LIST_ITEM_SIZE * items.len();
        let mut frame = vec![0u8; body_size + 28];
        frame[RESPONSE_TYPE_OFFSET] = AH_LIST_RESPONSE_TYPE;
        frame[AH_LIST_TOTAL_COUNT_OFFSET..AH_LIST_TOTAL_COUNT_OFFSET + 2]
            .copy_from_slice(&total.to_le_bytes());
        if is_final {
            assert_eq!(total as usize - offset, items.len());
            frame[RESPONSE_FLAGS_OFFSET] = RESPONSE_FINAL_FLAG;
        }
        frame[RESPONSE_BODY_SIZE_OFFSET..RESPONSE_BODY_SIZE_OFFSET + 2]
            .copy_from_slice(&(body_size as u16).to_le_bytes());
        for (i, &(id, single, stack)) in items.iter().enumerate() {
            let off = AH_LIST_ITEMS_OFFSET + AH_LIST_ITEM_SIZE * i;
            frame[off..off + 2].copy_from_slice(&id.to_le_bytes());
            frame[off + 2..off + 6].copy_from_slice(&single.to_le_bytes());
            frame[off + 6..off + 10].copy_from_slice(&stack.to_le_bytes());
        }
        frame
    }

    #[test]
    fn encrypted_list_response_roundtrips_and_parses() {
        let mut client = SearchCrypto::new();
        let mut request = client.encode_ah_list_request(2, &[SORT_NAME], CLIENT_KEY);
        let mut server = LsbServer::new();
        server.decrypt(&mut request);
        assert!(server.validate(&request));

        let items = [(4096u16, 120u32, 1100u32), (4097, 0, 900)];
        let mut response = build_list_response(2, 0, &items, true);
        server.encrypt(&mut response);

        let body = client.decrypt_response(&response).expect("decrypt");
        let page = parse_ah_list(&body).expect("parse");
        assert_eq!(page.total_count, 2);
        assert!(page.is_final);
        assert_eq!(
            page.listings,
            vec![
                AhListing {
                    item_id: 4096,
                    singles_for_sale: 120,
                    stacks_for_sale: Some(1100)
                },
                AhListing {
                    item_id: 4097,
                    singles_for_sale: 0,
                    stacks_for_sale: Some(900)
                },
            ]
        );
    }

    #[test]
    fn tampered_response_fails_integrity_check() {
        let mut client = SearchCrypto::new();
        let mut request = client.encode_ah_history_request(640, false, CLIENT_KEY);
        let mut server = LsbServer::new();
        server.decrypt(&mut request);

        let mut response = build_list_response(1, 0, &[(640, 10, 0)], true);
        server.encrypt(&mut response);
        response[AH_LIST_ITEMS_OFFSET] ^= 0x01;
        assert_eq!(
            client.decrypt_response(&response),
            Err(SearchError::BadHash)
        );
    }

    #[test]
    fn stale_key_state_cannot_decrypt_response() {
        let mut client = SearchCrypto::new();
        let mut request = client.encode_ah_list_request(2, &[], CLIENT_KEY);
        let mut server = LsbServer::new();
        server.decrypt(&mut request);

        let mut response = build_list_response(0, 0, &[], true);
        server.encrypt(&mut response);

        let fresh = SearchCrypto::new();
        assert!(fresh.decrypt_response(&response).is_err());
        assert!(client.decrypt_response(&response).is_ok());
    }

    #[test]
    fn multi_packet_list_final_marker() {
        let total: u16 = 25;
        let page1_items: Vec<(u16, u32, u32)> =
            (0..20).map(|i| (100 + i as u16, i * 10, i * 11)).collect();
        let page1 = build_list_response(total, 0, &page1_items, false);
        let parsed1 = parse_ah_list(&page1).unwrap();
        assert_eq!(parsed1.total_count, 25);
        assert!(!parsed1.is_final);
        assert_eq!(parsed1.listings.len(), AH_LIST_ITEMS_PER_PACKET);
        assert_eq!(
            rd_u16(&page1, RESPONSE_BODY_SIZE_OFFSET) as usize,
            AH_LIST_ITEMS_OFFSET + AH_LIST_ITEM_SIZE * AH_LIST_ITEMS_PER_PACKET
        );

        let page2_items: Vec<(u16, u32, u32)> =
            (20..25).map(|i| (100 + i as u16, i * 10, i * 11)).collect();
        let page2 = build_list_response(total, 20, &page2_items, true);
        let parsed2 = parse_ah_list(&page2).unwrap();
        assert!(parsed2.is_final);
        assert_eq!(parsed2.listings.len(), 5);
        assert_eq!(parsed2.listings[4].item_id, 124);

        let empty = build_list_response(0, 0, &[], true);
        let parsed = parse_ah_list(&empty).unwrap();
        assert_eq!(parsed.total_count, 0);
        assert!(parsed.is_final);
        assert!(parsed.listings.is_empty());
    }

    fn build_history_response(
        item_id: u16,
        price: u32,
        category: u16,
        rows: &[(u32, u32, &str, &str)],
    ) -> Vec<u8> {
        assert!(rows.len() <= AH_HISTORY_MAX_ROWS);
        let body_size = AH_HISTORY_ROWS_OFFSET + AH_HISTORY_ROW_SIZE * rows.len();
        let mut frame = vec![0u8; body_size + 28];
        frame[RESPONSE_FLAGS_OFFSET] = RESPONSE_FINAL_FLAG;
        frame[RESPONSE_TYPE_OFFSET] = AH_HISTORY_RESPONSE_TYPE;
        frame[0x10..0x12].copy_from_slice(&item_id.to_le_bytes());
        frame[AH_HISTORY_ITEM_OFFSET..AH_HISTORY_ITEM_OFFSET + 2]
            .copy_from_slice(&item_id.to_le_bytes());
        frame[AH_HISTORY_OPEN_LISTINGS_OFFSET..AH_HISTORY_OPEN_LISTINGS_OFFSET + 4]
            .copy_from_slice(&price.to_le_bytes());
        frame[AH_HISTORY_CATEGORY_OFFSET..AH_HISTORY_CATEGORY_OFFSET + 2]
            .copy_from_slice(&category.to_le_bytes());
        if !rows.is_empty() {
            frame[RESPONSE_BODY_SIZE_OFFSET..RESPONSE_BODY_SIZE_OFFSET + 2]
                .copy_from_slice(&(body_size as u16).to_le_bytes());
        }
        for (i, &(sale, date, seller, buyer)) in rows.iter().enumerate() {
            let off = AH_HISTORY_ROWS_OFFSET + AH_HISTORY_ROW_SIZE * i;
            frame[off..off + 4].copy_from_slice(&sale.to_le_bytes());
            frame[off + 4..off + 8].copy_from_slice(&date.to_le_bytes());
            frame[off + AH_HISTORY_ROW_SELLER_OFFSET..][..seller.len()]
                .copy_from_slice(seller.as_bytes());
            frame[off + AH_HISTORY_ROW_BUYER_OFFSET..][..buyer.len()]
                .copy_from_slice(buyer.as_bytes());
        }
        frame
    }

    #[test]
    fn history_response_parses() {
        let rows = [
            (1180u32, 1_754_000_000u32, "Sellera", "Buyerb"),
            (2670, 1_754_100_000, "Atti", "Verilight"),
        ];
        let frame = build_history_response(4096, 120, 12, &rows);
        let history = parse_ah_history(&frame).unwrap();
        assert_eq!(history.item_id, 4096);
        assert_eq!(history.open_listings, 120);
        assert_eq!(history.category, 12);
        assert_eq!(history.sales.len(), 2);
        assert_eq!(
            history.sales[0],
            AhSale {
                price: 1180,
                sell_date: 1_754_000_000,
                seller: "Sellera".into(),
                buyer: "Buyerb".into(),
            }
        );
        assert_eq!(history.sales[1].buyer, "Verilight");
    }

    #[test]
    fn history_response_with_no_sales_parses_empty() {
        let frame = build_history_response(4096, 0, 12, &[]);
        let history = parse_ah_history(&frame).unwrap();
        assert!(history.sales.is_empty());
        assert_eq!(history.open_listings, 0);
    }

    #[test]
    fn encrypted_history_response_roundtrips() {
        let mut client = SearchCrypto::new();
        let mut request = client.encode_ah_history_request(4096, true, CLIENT_KEY);
        let mut server = LsbServer::new();
        server.decrypt(&mut request);
        assert!(server.validate(&request));

        let mut response =
            build_history_response(4096, 1100, 12, &[(1100, 1_754_000_000, "Atti", "Buyerb")]);
        server.encrypt(&mut response);

        let body = client.decrypt_response(&response).expect("decrypt");
        let history = parse_ah_history(&body).expect("parse");
        assert_eq!(history.item_id, 4096);
        assert_eq!(history.sales.len(), 1);
        assert_eq!(history.sales[0].seller, "Atti");
    }

    #[test]
    fn scraped_key_and_request_types_have_expected_shape() {
        assert_eq!(SEARCH_BASE_KEY.len(), FULL_KEY_LEN);
        assert_eq!(&SEARCH_BASE_KEY[CLIENT_KEY_SPLICE..], &[0u8; 8]);
        assert_ne!(SEARCH_BASE_KEY[0], 0);
        assert_ne!(TCP_AH_REQUEST, TCP_AH_REQUEST_MORE);
        assert_ne!(TCP_AH_HISTORY_SINGLE, TCP_AH_HISTORY_STACK);
        // Retail's response type is the request type with the top bit set
        // (auction_list.cpp m_offset vs TCP_AH_REQUEST; auction_history.cpp CAHHistoryPacket::CAHHistoryPacket vs
        // TCP_AH_HISTORY_SINGLE, "masked as val & 0x1F" per atom0s).
        assert_eq!(
            AH_LIST_RESPONSE_TYPE & AH_RESPONSE_TYPE_REQUEST_MASK,
            TCP_AH_REQUEST
        );
        assert_eq!(
            AH_HISTORY_RESPONSE_TYPE & AH_RESPONSE_TYPE_REQUEST_MASK,
            TCP_AH_HISTORY_SINGLE
        );
    }

    /// A reference capture under `testdata/search`: (request, response).
    fn capture(text: &str) -> (Vec<u8>, Vec<u8>) {
        let frame = |label: &str| {
            let hex = text
                .lines()
                .find_map(|line| line.strip_prefix(label))
                .expect("fixture line")
                .trim();
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect::<Vec<u8>>()
        };
        (frame("request "), frame("response "))
    }

    const ANONYMOUS_CAPTURE: &str = include_str!("../testdata/search/group_list_anonymous.hex");
    const LEADER_SHOWN_CAPTURE: &str =
        include_str!("../testdata/search/group_list_leader_shown.hex");
    // The reference's per-connection words, read from the captured request:
    // the trailer key and the plaintext `len-0x18` word.
    const REFERENCE_CLIENT_KEY: u32 = 0x191A_58B7;
    const REFERENCE_SEED: u32 = 0x093D_CEE2;

    #[test]
    fn group_list_request_matches_the_reference_bytes() {
        let (request, _) = capture(ANONYMOUS_CAPTURE);
        let mut client = SearchCrypto::new();
        let frame =
            client.encode_group_list_request_seeded(15, REFERENCE_CLIENT_KEY, REFERENCE_SEED);
        assert_eq!(frame, request);
    }

    const LINKSHELL_CAPTURE: &str = include_str!("../testdata/search/linkshell_list_singleton.hex");

    /// Link List request and its one-member answer, as the reference exchanged
    /// them. The server-side decrypt supplies the connection words.
    #[test]
    fn linkshell_list_replays_the_reference_capture() {
        let (mut request, response) = capture(LINKSHELL_CAPTURE);
        let sent = request.clone();
        let mut server = LsbServer::new();
        server.decrypt(&mut request);
        assert!(server.validate(&request));
        assert_eq!(request[REQUEST_TYPE_OFFSET], TCP_GROUP_LIST);
        let selectors: Vec<u32> = (0..GROUP_LIST_SELECTOR_COUNT)
            .map(|i| rd_u32(&request, GROUP_LIST_SELECTOR_OFFSET + 4 * i))
            .collect();
        assert_eq!(selectors, [0, 0, 7, 0]);

        let client_key = rd_u32(&sent, sent.len() - TRAILER_KEY_SIZE);
        let seed = rd_u32(&server.key, SERVER_KEY_SPLICE);
        let mut client = SearchCrypto::new();
        assert_eq!(
            client.encode_linkshell_list_request_seeded(7, client_key, seed),
            sent
        );
        let body = client.decrypt_response(&response).expect("decrypt");
        let frame = parse_player_list_frame(&body).expect("parse");
        assert!(frame.is_final);
        assert_eq!(frame.players.len(), 1);
        let member = &frame.players[0];
        assert_eq!(
            (member.name.as_str(), member.id, member.zone),
            ("Surveythrr", Some(13), Some(100))
        );
        assert!(member.has_flag(player_flag::ANONYMOUS));
        assert_eq!(
            member.linkshells,
            Some(LinkshellMembership {
                ranks: [1, 0, 0],
                ids: [7, 0, 0]
            })
        );
    }

    #[test]
    fn player_list_frames_scan_to_the_body_end_and_report_the_final_flag() {
        let entry = |name: &str, id: u32| {
            let mut fields = vec![(player_tag::NAME as u32, 5), (name.len() as u32, 4)];
            fields.extend(name.bytes().map(|b| (b as u32, 7)));
            fields.extend([
                (player_tag::LINKSHELLS as u32, 5),
                (2, 8),
                (0, 8),
                (0, 8),
                (9, 32),
                (0, 32),
                (0, 32),
                (player_tag::ID as u32, 5),
                (id, 20),
            ]);
            pack(&fields)
        };
        // The count field covers the whole answer, so it stays larger than this frame.
        let mut body = group_list_body(&[entry("Ann", 1), entry("Bo", 2)]);
        body[GROUP_LIST_COUNT_OFFSET] = 9;
        let frame = parse_player_list_frame(&body).expect("parse");
        assert!(!frame.is_final);
        assert_eq!(frame.players.len(), 2);
        assert_eq!(frame.players[1].name, "Bo");
        assert_eq!(frame.players[1].linkshells.unwrap().ranks, [2, 0, 0]);
        assert_eq!(frame.players[1].linkshell_rank(9), Some(2));
        assert_eq!(frame.players[1].linkshell_rank(0), None);
        assert_eq!(frame.players[1].linkshell_rank(7), None);
        body[RESPONSE_FLAGS_OFFSET] = RESPONSE_FINAL_FLAG;
        assert!(parse_player_list_frame(&body).unwrap().is_final);
    }

    #[test]
    fn group_list_request_decodes_on_the_server_side() {
        let mut frame = SearchCrypto::new().encode_group_list_request(0x0102_0304, CLIENT_KEY);
        let mut server = LsbServer::new();
        server.decrypt(&mut frame);
        assert!(server.validate(&frame));
        assert_eq!(frame[REQUEST_TYPE_OFFSET], TCP_GROUP_LIST);
        assert_eq!(rd_u32(&frame, GROUP_LIST_PARTY_ID_OFFSET), 0x0102_0304);
        // Alliance and linkshell ids stay zero.
        assert!(frame[0x14..0x20].iter().all(|&b| b == 0));
    }

    #[test]
    fn group_list_response_parses_anonymous_members() {
        let (_, response) = capture(ANONYMOUS_CAPTURE);
        let mut client = SearchCrypto::new();
        client.encode_group_list_request_seeded(15, REFERENCE_CLIENT_KEY, REFERENCE_SEED);
        let body = client.decrypt_response(&response).expect("decrypt");
        let page = parse_group_list(&body).expect("parse");
        let anonymous = |name: &str, id, flags1| SearchPlayer {
            name: name.into(),
            id: Some(id),
            zone: Some(230),
            flags1,
            flags2: flags1 as u32,
            languages: 2,
            ..SearchPlayer::default()
        };
        assert_eq!(
            page.players,
            vec![
                anonymous("Surveyfoun", 16, 0x6000),
                anonymous("Surveyfour", 15, 0x6008),
            ]
        );
        assert!(page.players[1].has_flag(player_flag::PARTY_LEADER));
        assert!(page.players[0].has_flag(player_flag::ANONYMOUS));
    }

    #[test]
    fn group_list_response_parses_a_shown_member() {
        let (mut request, response) = capture(LEADER_SHOWN_CAPTURE);
        let mut server = LsbServer::new();
        server.decrypt(&mut request);
        assert!(server.validate(&request));
        assert_eq!(request[REQUEST_TYPE_OFFSET], TCP_GROUP_LIST);
        assert_eq!(rd_u32(&request, GROUP_LIST_PARTY_ID_OFFSET), 15);
        let client = SearchCrypto { key: server.key };
        let body = client.decrypt_response(&response).expect("decrypt");
        let page = parse_group_list(&body).expect("parse");
        assert_eq!(page.players.len(), 2);
        assert_eq!(
            page.players[1],
            SearchPlayer {
                name: "Surveyfour".into(),
                id: Some(15),
                zone: Some(230),
                nation: Some(0),
                jobs: Some(MainSub { main: 19, sub: 4 }),
                levels: Some(MainSub { main: 99, sub: 49 }),
                race: Some(1),
                rank: Some(1),
                flags1: 0x2008,
                flags2: 0x2008,
                comment_type: None,
                languages: 2,
                linkshells: None,
            }
        );
    }

    /// Packs fields most significant bit first, independently of BitReader.
    fn pack(fields: &[(u32, usize)]) -> Vec<u8> {
        let bits: Vec<bool> = fields
            .iter()
            .flat_map(|&(v, w)| (0..w).rev().map(move |i| v >> i & 1 == 1))
            .collect();
        bits.chunks(8)
            .map(|c| {
                c.iter()
                    .enumerate()
                    .fold(0u8, |b, (i, &on)| b | (on as u8) << (7 - i))
            })
            .collect()
    }

    fn group_list_body(entries: &[Vec<u8>]) -> Vec<u8> {
        let mut body = vec![0u8; GROUP_LIST_ENTRIES_OFFSET];
        body[RESPONSE_TYPE_OFFSET] = GROUP_LIST_RESPONSE_TYPE;
        body[GROUP_LIST_COUNT_OFFSET] = entries.len() as u8;
        for e in entries {
            body.push(e.len() as u8);
            body.extend_from_slice(e);
        }
        let end = body.len() as u16;
        body[RESPONSE_BODY_SIZE_OFFSET..RESPONSE_BODY_SIZE_OFFSET + 2]
            .copy_from_slice(&end.to_le_bytes());
        body.resize(body.len() + 0x18, 0);
        body
    }

    #[test]
    fn group_list_entry_reads_a_comment_field() {
        let entry = pack(&[
            (player_tag::NAME as u32, 5),
            (2, 4),
            (b'A' as u32, 7),
            (b'b' as u32, 7),
            (player_tag::COMMENT as u32, 5),
            (0xDEAD_BEEF, 32),
            (player_tag::ID as u32, 5),
            (0xF_FFFF, 20),
        ]);
        let page = parse_group_list(&group_list_body(&[entry])).expect("parse");
        assert_eq!(page.players[0].name, "Ab");
        assert_eq!(page.players[0].comment_type, Some(0xDEAD_BEEF));
        assert_eq!(page.players[0].id, Some(0xF_FFFF));
    }

    #[test]
    fn group_list_rejects_unknown_tags_and_overruns() {
        let unknown = pack(&[(0x09, 5), (0, 11)]);
        assert!(matches!(
            parse_group_list(&group_list_body(&[unknown])),
            Err(SearchError::BadPlayerEntry { .. })
        ));
        let mut overrun = group_list_body(&[pack(&[(player_tag::AREA as u32, 5), (230, 10)])]);
        overrun[GROUP_LIST_ENTRIES_OFFSET] = 0x40;
        assert!(matches!(
            parse_group_list(&overrun),
            Err(SearchError::BadPlayerEntry { .. })
        ));
        let mut wrong_type = group_list_body(&[]);
        wrong_type[RESPONSE_TYPE_OFFSET] = AH_LIST_RESPONSE_TYPE;
        assert!(matches!(
            parse_group_list(&wrong_type),
            Err(SearchError::UnexpectedType { .. })
        ));
    }

    const AREA_CAPTURE: &str = include_str!("../testdata/search/player_search_area.hex");
    const AREA_230_CAPTURE: &str = include_str!("../testdata/search/player_search_area_230.hex");
    const WORLD_CAPTURE: &str = include_str!("../testdata/search/player_search_world.hex");
    const JOB_WAR_CAPTURE: &str = include_str!("../testdata/search/player_search_job_war.hex");
    const LEVELS_CAPTURE: &str = include_str!("../testdata/search/player_search_levels_40_60.hex");
    const JOB_LEVELS_CAPTURE: &str =
        include_str!("../testdata/search/player_search_job_whm_levels_40_60.hex");
    const SCH_CAPTURE: &str =
        include_str!("../testdata/search/player_search_job_sch_levels_90_99.hex");
    const REVERSED_CAPTURE: &str =
        include_str!("../testdata/search/player_search_levels_reversed_60_50.hex");
    const MUTE_LIST_CAPTURE: &str = include_str!("../testdata/search/player_search_mute_list.hex");
    const FIND_MEMBER_CAPTURE: &str =
        include_str!("../testdata/search/player_search_find_member.hex");
    const FIND_MEMBER_NONE_CAPTURE: &str =
        include_str!("../testdata/search/player_search_find_member_none.hex");

    /// Party > Find Member from West Ronfaure: the zones of the region in the
    /// order Current Region sends them, then the seeker flags.
    #[test]
    fn find_member_search_replays_the_reference_captures() {
        let zones = vec![167, 190, 142, 141, 140, 101, 100];
        let request = PlayerSearchRequest::Seekers(zones);
        assert!(request.fits_frame());
        let (_, _, page) = replay_player_search(FIND_MEMBER_CAPTURE, request.clone());
        assert_eq!(page.total, 2);
        let names: Vec<_> = page.players.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Surveynat", "Surveyref"]);
        let (_, _, page) = replay_player_search(FIND_MEMBER_NONE_CAPTURE, request);
        assert_eq!(page.total, 0);
        assert!(page.players.is_empty());
    }

    const REGION_CAPTURE: &str = include_str!("../testdata/search/player_search_region.hex");
    const REGION_FAUREGANDI_CAPTURE: &str =
        include_str!("../testdata/search/player_search_region_fauregandi.hex");

    /// Replays one captured player search: the server-side decrypt supplies
    /// the reference's connection words, Kuluu encodes `request` under them,
    /// and both plaintext queries must agree up to the query end. Returns the
    /// sent frame, Kuluu's frame and the decoded answer.
    fn replay_player_search(
        text: &str,
        request: PlayerSearchRequest,
    ) -> (Vec<u8>, Vec<u8>, PlayerSearchPage) {
        let (sent, response) = capture(text);
        let mut reference = sent.clone();
        let mut server = LsbServer::new();
        server.decrypt(&mut reference);
        assert!(server.validate(&reference));
        let client_key = rd_u32(&sent, sent.len() - TRAILER_KEY_SIZE);
        let seed = rd_u32(&server.key, SERVER_KEY_SPLICE);

        let mut client = SearchCrypto::new();
        let ours = client.encode_player_search_request_seeded(request, client_key, seed);
        let mut plain = ours.clone();
        LsbServer::new().decrypt(&mut plain);
        let query_end = rd_u16(&reference, PLAYER_SEARCH_QUERY_END_OFFSET) as usize;
        assert_eq!(plain[..query_end], reference[..query_end]);

        let body = client.decrypt_response(&response).expect("decrypt");
        let page = parse_player_search(&body).expect("parse");
        (sent, ours, page)
    }

    /// The fresh Current Area request carries no stale tail, so every byte
    /// matches the reference's.
    #[test]
    fn current_area_search_replays_the_reference_capture() {
        let (sent, ours, page) =
            replay_player_search(AREA_CAPTURE, PlayerSearchRequest::area(107).unwrap());
        assert_eq!(ours, sent);
        assert_eq!(page.total, 2);
        assert!(page.is_final);
        let rows: Vec<_> = page
            .players
            .iter()
            .map(|p| (p.name.as_str(), p.zone, p.has_flag(player_flag::ANONYMOUS)))
            .collect();
        assert_eq!(
            rows,
            [
                ("Surveynat", Some(107), true),
                ("Surveyref", Some(107), true)
            ]
        );
    }

    /// The second captured zone differs from the first only in the zone byte.
    #[test]
    fn current_area_search_in_a_second_zone_replays_the_reference_capture() {
        let (_, _, page) =
            replay_player_search(AREA_230_CAPTURE, PlayerSearchRequest::area(230).unwrap());
        assert_eq!(page.total, 1);
        let player = &page.players[0];
        assert_eq!(player.name, "Surveyfivr");
        assert_eq!(player.zone, Some(230));
        assert_eq!(player.jobs, Some(MainSub { main: 20, sub: 3 }));
        assert_eq!(player.levels, Some(MainSub { main: 99, sub: 49 }));
        assert_eq!((player.race, player.rank), (Some(1), Some(1)));
    }

    #[test]
    fn world_search_replays_the_reference_capture() {
        let (_, ours, page) = replay_player_search(
            WORLD_CAPTURE,
            PlayerSearchRequest::World(PlayerSearchFilter::default()),
        );
        let mut plain = ours;
        LsbServer::new().decrypt(&mut plain);
        assert_eq!(plain[REQUEST_TYPE_OFFSET], TCP_SEARCH_ALL);
        assert_eq!(page.total, 4);
        let zones: Vec<_> = page.players.iter().map(|p| p.zone).collect();
        assert_eq!(zones, [Some(248), Some(248), Some(107), Some(107)]);
        assert!(!page.players[0].has_flag(player_flag::ANONYMOUS));
    }

    #[test]
    fn mute_list_search_replays_the_reference_capture() {
        let (_, ours, page) =
            replay_player_search(MUTE_LIST_CAPTURE, PlayerSearchRequest::MuteList);
        let mut plain = ours;
        LsbServer::new().decrypt(&mut plain);
        assert_eq!(plain[REQUEST_TYPE_OFFSET], TCP_SEARCH_ALL);
        assert_eq!(page.total, 1);
        assert_eq!(page.players[0].name, "Surveyfoun");
    }

    /// The reference's requests of
    /// docs/search-refine-request-bytes-reference-implement-084c-w484-20261225.json:
    /// each condition set must reproduce its recorded bytes and request type.
    fn assert_set_bytes(set: &SearchConditionSet, request_type: u8, recorded: &str) {
        let request = PlayerSearchRequest::combined(set.clone()).unwrap();
        let (sent_type, conditions) = request.wire();
        let sent: String = conditions.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            (sent_type, sent.as_str()),
            (request_type, recorded),
            "{set:?}"
        );
        assert!(request.fits_frame(), "{set:?}");
    }

    const REFINE_ZONE: u16 = 230;
    const REFINE_REGION: [u16; 4] = [233, 232, 231, 230];
    const WAR: u8 = 1;
    const MNK: u8 = 2;
    const PLD: u8 = 7;
    const ELVAAN: u8 = 1;

    fn here() -> SearchConditionSet {
        SearchConditionSet {
            reach: SearchReach::Zone(REFINE_ZONE),
            ..Default::default()
        }
    }

    #[test]
    fn refine_rows_add_to_the_current_area_in_the_recorded_order() {
        use crate::map::search_comment::Genre;
        let mut set = here();
        set.add(SearchCriterion::Country(0));
        assert_set_bytes(&set, TCP_SEARCH, "00240a7304");
        set.set_levels((10, 10));
        assert_set_bytes(&set, TCP_SEARCH, "004428284814e608");
        set.add(SearchCriterion::Rank(2));
        assert_set_bytes(&set, TCP_SEARCH, "004428284814e609040808");
        set.add(SearchCriterion::Request);
        assert_set_bytes(&set, TCP_SEARCH, "004428284814e6086400020810158400000000");
        set.add(SearchCriterion::Linkshell(5));
        assert_set_bytes(
            &set,
            TCP_SEARCH,
            "004428284814e608640002081012c00000016c20000000",
        );
        set.add(SearchCriterion::Linkshell2(7));
        assert_set_bytes(
            &set,
            TCP_SEARCH,
            "004428284814e608640002081012c0000001660000000f6100000000",
        );
        set.add(SearchCriterion::Comment(Genre::ExpParty));
        assert_set_bytes(
            &set,
            TCP_SEARCH,
            "004428284814e608640002081012c0000001660000000f100000010b0800000000",
        );

        let mut set = here();
        set.job = Some(WAR);
        assert_set_bytes(&set, TCP_SEARCH, "0034214e6080");
        set.add(SearchCriterion::Country(0));
        assert_set_bytes(&set, TCP_SEARCH, "00342240a73040");
        set.add(SearchCriterion::Rank(2));
        assert_set_bytes(&set, TCP_SEARCH, "00342240a73048204040");
    }

    #[test]
    fn level_and_master_level_carry_the_range_set_last() {
        let mut set = here();
        set.set_levels((5, 10));
        assert_set_bytes(&set, TCP_SEARCH, "0044142829cc10");
        set.set_master_levels((0, 0));
        assert_set_bytes(&set, TCP_SEARCH, "00440000e80000539820");
        set.add(SearchCriterion::Race(ELVAAN));
        assert_set_bytes(&set, TCP_SEARCH, "00440000e80001510a7304");

        let mut set = here();
        set.add(SearchCriterion::Race(ELVAAN));
        assert_set_bytes(&set, TCP_SEARCH, "0054429cc100");
        set.set_master_levels((0, 0));
        assert_set_bytes(&set, TCP_SEARCH, "00740000a885398200");
        set.set_levels((5, 10));
        assert_set_bytes(&set, TCP_SEARCH, "00441428e82851510a7304");
    }

    #[test]
    fn a_name_and_a_second_job_keep_the_recorded_bytes() {
        let mut set = here();
        set.job = Some(MNK);
        assert_set_bytes(&set, TCP_SEARCH, "0034414e6080");
        set.name = Some("Lobbyrtwo".into());
        assert_set_bytes(&set, TCP_SEARCH, "02999bf162f3cba77de34414e608");
        set.job = Some(PLD);
        assert_set_bytes(&set, TCP_SEARCH, "02999bf162f3cba77de34e14e608");
    }

    #[test]
    fn all_areas_and_region_queries_take_conditions() {
        let mut set = SearchConditionSet::default();
        assert_set_bytes(&set, TCP_SEARCH_ALL, "00");
        set.add(SearchCriterion::Race(ELVAAN));
        assert_set_bytes(&set, TCP_SEARCH_ALL, "005440");
        set.set_master_levels((0, 0));
        assert_set_bytes(&set, TCP_SEARCH_ALL, "00740000a880");

        let mut set = SearchConditionSet {
            reach: SearchReach::Zones(REFINE_REGION.to_vec()),
            ..Default::default()
        };
        assert_set_bytes(&set, TCP_SEARCH_ALL, "0014e90a740539c29cc100");
        set.add(SearchCriterion::Race(ELVAAN));
        assert_set_bytes(&set, TCP_SEARCH_ALL, "0054429d214e80a738539820");
        set.job = Some(WAR);
        assert_set_bytes(&set, TCP_SEARCH_ALL, "0034254429d214e80a7385398200");
    }

    #[test]
    fn word_searches_mute_list_requests_and_find_member_keep_their_conditions() {
        let mut set = SearchConditionSet {
            end_tag: true,
            ..Default::default()
        };
        assert_set_bytes(&set, TCP_SEARCH_ALL, "0010");
        let mut unity = set.clone();
        unity.add(SearchCriterion::Unity(1));
        assert_set_bytes(&unity, TCP_SEARCH_ALL, "0010c800058010000000");
        set.job = Some(WAR);
        assert_set_bytes(&set, TCP_SEARCH_ALL, "00342100");

        let mut set = SearchConditionSet {
            end_tag: true,
            job: Some(WAR),
            ..Default::default()
        };
        set.set_levels((1, 10));
        assert_set_bytes(&set, TCP_SEARCH_ALL, "00440428684200");
        set.add(SearchCriterion::Race(ELVAAN));
        assert_set_bytes(&set, TCP_SEARCH_ALL, "00440428684a8840");

        let mut set = SearchConditionSet::default();
        set.ask_muted();
        assert_set_bytes(&set, TCP_SEARCH_ALL, "00640002c400000000");
        set.job = Some(WAR);
        assert_set_bytes(&set, TCP_SEARCH_ALL, "00342640002c40000000");

        let mut set = SearchConditionSet {
            held_requests: Some(Vec::new()),
            ..Default::default()
        };
        assert_set_bytes(&set, TCP_SEARCH_ALL, "0180");
        set.job = Some(WAR);
        assert_set_bytes(&set, TCP_SEARCH_ALL, "003438");
        assert_eq!(
            PlayerSearchRequest::combined(set).unwrap().name_list(),
            [0, 0]
        );

        let mut set = SearchConditionSet {
            reach: SearchReach::Zones(REFINE_REGION.to_vec()),
            ..Default::default()
        };
        set.ask_seekers();
        assert_set_bytes(&set, TCP_SEARCH_ALL, "0014e90a740539c29cc10cc0105800020080");
        set.job = Some(WAR);
        assert_set_bytes(
            &set,
            TCP_SEARCH_ALL,
            "0034214e90a740539c29cc10cc01058000200800",
        );
    }

    /// The Search rows' linkshell requests and a comment category.
    #[test]
    fn single_criteria_in_a_condition_set_replay_the_recorded_bytes() {
        use crate::map::search_comment::Genre;
        for (criterion, recorded) in [
            (SearchCriterion::Linkshell(5), "0014e608b000000050"),
            (SearchCriterion::Linkshell2(7), "0014e6093000000070"),
            (
                SearchCriterion::Comment(Genre::BattleContent),
                "0014e6091000000200",
            ),
        ] {
            let request = PlayerSearchRequest::criterion(REFINE_ZONE, criterion).unwrap();
            let (request_type, conditions) = request.wire();
            let sent: String = conditions.iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!((request_type, sent.as_str()), (TCP_SEARCH, recorded));
            let mut set = here();
            set.add(criterion);
            assert_set_bytes(&set, TCP_SEARCH, recorded);
        }
    }

    fn filter(job: Option<u8>, levels: Option<(u8, u8)>) -> PlayerSearchFilter {
        PlayerSearchFilter {
            job,
            levels,
            name: None,
        }
    }

    /// Each filtered search of La Theine Plateau (zone 102) encodes to the
    /// captured query bytes and each answer decodes to its count.
    const LINK_NAME_CAPTURE: &str = include_str!("../testdata/search/player_search_link_name.hex");

    /// The Link menu's Search row asks for one name; the reference's query
    /// is a type 0 request whose condition is a flag, a 5-bit length and the
    /// name in 7-bit characters.
    #[test]
    fn name_search_replays_the_reference_capture() {
        let (sent, ours, page) = replay_player_search(
            LINK_NAME_CAPTURE,
            PlayerSearchRequest::Name("Surveyfoun".into()),
        );
        // The replay already compares the decrypted query with the capture.
        assert_eq!(ours.len(), sent.len());
        let (request_type, conditions) = PlayerSearchRequest::Name("Surveyfoun".into()).wire();
        assert_eq!(request_type, PLAYER_SEARCH_NAME_TYPE);
        assert_eq!(conditions.len(), 11);
        assert_eq!(page.total, 1);
        assert_eq!(page.players[0].name, "Surveyfoun");
    }

    #[test]
    fn filtered_searches_replay_the_reference_captures() {
        let cases = [
            (JOB_WAR_CAPTURE, filter(Some(1), None), 0),
            (LEVELS_CAPTURE, filter(None, Some((40, 60))), 0),
            (JOB_LEVELS_CAPTURE, filter(Some(3), Some((40, 60))), 0),
            (SCH_CAPTURE, filter(Some(20), Some((90, 99))), 0),
            (REVERSED_CAPTURE, filter(None, Some((60, 50))), 1),
        ];
        for (capture, filter, total) in cases {
            let request = PlayerSearchRequest::area_filtered(102, filter).unwrap();
            let (_, _, page) = replay_player_search(capture, request);
            assert_eq!(page.total, total);
            assert_eq!(page.players.len(), usize::from(total));
            assert!(page.is_final);
        }
    }

    #[test]
    fn filter_conditions_are_the_captured_bit_layout() {
        let conditions = |job, levels| {
            let request = PlayerSearchRequest::area_filtered(102, filter(job, levels)).unwrap();
            request
                .wire()
                .1
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        };
        assert_eq!(conditions(None, None), "00146608");
        assert_eq!(conditions(Some(1), None), "003421466080");
        assert_eq!(conditions(None, Some((40, 60))), "0044a0f028cc10");
        assert_eq!(conditions(Some(3), Some((40, 60))), "0044a0f068c28cc100");
        assert_eq!(conditions(Some(20), Some((90, 99))), "0045698c6d028cc100");
    }

    /// Current Region lists the zones of the player's region in the order the
    /// client holds them, with no other condition.
    #[test]
    fn region_search_replays_the_reference_capture() {
        let zones = vec![173, 191, 143, 172, 107, 106];
        let (_, ours, page) =
            replay_player_search(REGION_CAPTURE, PlayerSearchRequest::Zones(zones));
        let mut plain = ours;
        LsbServer::new().decrypt(&mut plain);
        assert_eq!(plain[REQUEST_TYPE_OFFSET], TCP_SEARCH_ALL);
        assert_eq!(page.total, 1);
    }

    /// A second region query: Fauregandi lists four zones, drawn in the order
    /// 111, 166, 204, 9 and sent in the reverse of it.
    #[test]
    fn a_second_region_search_replays_the_reference_capture() {
        let zones = vec![9, 204, 166, 111];
        let (_, _, page) =
            replay_player_search(REGION_FAUREGANDI_CAPTURE, PlayerSearchRequest::Zones(zones));
        assert_eq!(page.total, 1);
    }

    /// All Areas from the area list sends the header with no end tag, one
    /// byte, unlike `/sea all`.
    #[test]
    fn the_all_areas_row_sends_the_bare_header() {
        assert_eq!(
            PlayerSearchRequest::WorldMenu.wire(),
            (TCP_SEARCH_ALL, vec![0x00])
        );
        assert_eq!(
            PlayerSearchRequest::World(PlayerSearchFilter::default()).wire(),
            (TCP_SEARCH_ALL, vec![0x00, 0x10])
        );
    }

    #[test]
    fn a_query_longer_than_the_fixed_frame_is_not_encodable() {
        assert!(PlayerSearchRequest::Zones(vec![1; 6]).fits_frame());
        assert!(PlayerSearchRequest::Zones(vec![1; 14]).fits_frame());
        assert!(!PlayerSearchRequest::Zones(vec![1; 16]).fits_frame());
    }

    #[test]
    fn area_requests_exist_for_zones_the_ten_bit_field_holds() {
        assert_eq!(
            PlayerSearchRequest::area(230),
            Some(PlayerSearchRequest::area(230).unwrap())
        );
        assert_eq!(PlayerSearchRequest::area(1024), None);
        assert!(PlayerSearchRequest::area(256).is_some());
    }

    #[test]
    fn player_search_rejects_a_group_list_answer() {
        assert!(matches!(
            parse_player_search(&group_list_body(&[])),
            Err(SearchError::UnexpectedType { .. })
        ));
    }

    const REQUEST_LIST_CAPTURE: &str =
        include_str!("../testdata/search/player_search_request_list.hex");
    const REQUEST_LIST_EMPTY_CAPTURE: &str =
        include_str!("../testdata/search/player_search_request_list_empty.hex");

    #[test]
    fn request_list_searches_replay_the_reference_captures() {
        let (_, _, page) = replay_player_search(
            REQUEST_LIST_CAPTURE,
            PlayerSearchRequest::RequestList(vec!["Surveyfivn".into()]),
        );
        assert_eq!(page.total, 1);
        assert_eq!(page.players[0].name, "Surveyfivn");
        assert_eq!(page.players[0].comment(), Some(0x11));
        let (_, _, page) = replay_player_search(
            REQUEST_LIST_EMPTY_CAPTURE,
            PlayerSearchRequest::RequestList(Vec::new()),
        );
        assert_eq!((page.total, page.players.len()), (0, 0));
    }

    #[test]
    fn a_long_request_list_ends_on_whole_cipher_blocks() {
        for count in [1, 2, 5, REQUEST_LIST_MAX + 5] {
            let names = (0..count).map(|i| format!("Player{i}")).collect();
            let mut frame = SearchCrypto::new()
                .encode_player_search_request(PlayerSearchRequest::RequestList(names), 7);
            let mut server = LsbServer::new();
            server.decrypt(&mut frame);
            assert!(server.validate(&frame), "{count} names");
            let listed = rd_u16(&frame, PLAYER_SEARCH_CONDITIONS_OFFSET + 2);
            assert_eq!(usize::from(listed), count.min(REQUEST_LIST_MAX));
        }
    }

    #[test]
    fn id_list_request_reaches_the_server_with_its_ids() {
        for count in [1, 2, ID_LIST_MAX + 5] {
            let ids: Vec<u32> = (100..100 + count as u32).collect();
            let mut frame = SearchCrypto::new().encode_id_list_request(&ids, 7);
            let mut server = LsbServer::new();
            server.decrypt(&mut frame);
            assert!(server.validate(&frame), "{count} ids");
            assert_eq!(frame[REQUEST_TYPE_OFFSET], ID_LIST_REQUEST_TYPE);
            let listed = usize::from(rd_u16(&frame, ID_LIST_COUNT_OFFSET));
            assert_eq!(listed, count.min(ID_LIST_MAX));
            for (i, id) in ids.iter().take(listed).enumerate() {
                assert_eq!(rd_u32(&frame, ID_LIST_IDS_OFFSET + 4 * i), *id);
            }
        }
    }

    const COMMENT_CAPTURE: &str = include_str!("../testdata/search/player_comment.hex");

    /// The reference's request holds stale bytes after the id, so the
    /// comparison stops at the end the request names.
    #[test]
    fn player_comment_replays_the_reference_capture() {
        let (sent, response) = capture(COMMENT_CAPTURE);
        let mut reference = sent.clone();
        let mut server = LsbServer::new();
        server.decrypt(&mut reference);
        assert!(server.validate(&reference));
        let client_key = rd_u32(&sent, sent.len() - TRAILER_KEY_SIZE);
        let seed = rd_u32(&server.key, SERVER_KEY_SPLICE);
        let mut client = SearchCrypto::new();
        let mut plain = client.encode_player_comment_request_seeded(18, client_key, seed);
        LsbServer::new().decrypt(&mut plain);
        let end = usize::from(rd_u16(&reference, PLAYER_SEARCH_QUERY_END_OFFSET));
        assert_eq!(plain[..end], reference[..end]);

        let body = client.decrypt_response(&response).expect("decrypt");
        assert_eq!(
            parse_player_comment(&body).expect("parse"),
            PlayerComment {
                id: 18,
                lines: [
                    "Seeking a party for merits now".into(),
                    "Second line here".into(),
                    String::new()
                ],
            }
        );
        assert!(matches!(
            parse_player_search(&body),
            Err(SearchError::UnexpectedType { .. })
        ));
    }
    /// The typed name, job and level words, with and without `all`. Each
    /// captured query must be reproduced up to its end.
    #[test]
    fn typed_word_searches_replay_the_reference_captures() {
        let words = |job, levels, name: Option<&str>| PlayerSearchFilter {
            job,
            levels,
            name: name.map(str::to_string),
        };
        let area = |filter| PlayerSearchRequest::area_filtered(100, filter).unwrap();
        let cases = [
            (
                include_str!("../testdata/search/player_search_word_all_name_absent.hex"),
                PlayerSearchRequest::World(words(None, None, Some("Shadenative"))),
                0,
            ),
            (
                include_str!("../testdata/search/player_search_word_all_name_prefix.hex"),
                PlayerSearchRequest::World(words(None, None, Some("sha"))),
                0,
            ),
            (
                include_str!("../testdata/search/player_search_word_all_name_zzqq.hex"),
                PlayerSearchRequest::World(words(None, None, Some("zzqq"))),
                0,
            ),
            (
                include_str!("../testdata/search/player_search_word_area_name_absent.hex"),
                area(words(None, None, Some("Shadenative"))),
                0,
            ),
            (
                include_str!("../testdata/search/player_search_word_area_job_whm_name.hex"),
                area(words(Some(3), None, Some("Surveyfivn"))),
                1,
            ),
            (
                include_str!("../testdata/search/player_search_word_all_job_whm.hex"),
                PlayerSearchRequest::World(words(Some(3), None, None)),
                1,
            ),
            (
                include_str!("../testdata/search/player_search_word_all_levels_90_99.hex"),
                PlayerSearchRequest::World(words(None, Some((90, 99)), None)),
                1,
            ),
            (
                include_str!("../testdata/search/player_search_word_all_job_whm_levels_90_99.hex"),
                PlayerSearchRequest::World(words(Some(3), Some((90, 99)), None)),
                1,
            ),
        ];
        for (capture, request, total) in cases {
            let (_, _, page) = replay_player_search(capture, request.clone());
            assert_eq!(page.total, total, "{request:?}");
        }
    }

    /// The request type and condition hex of a criterion search from zone 230,
    /// the zone of the recorded picks
    /// (docs/menu-observations-party-search-concierge-gamepad-implement-084c-w261-20261225.json).
    fn assert_recorded_conditions(criterion: SearchCriterion, recorded: &str) {
        let (request_type, conditions) = PlayerSearchRequest::criterion(230, criterion)
            .expect("observed criterion")
            .wire();
        assert_eq!(request_type, TCP_SEARCH);
        let hex: String = conditions.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, recorded);
    }

    #[test]
    fn request_row() {
        assert_recorded_conditions(SearchCriterion::Request, "0014e608640002c200000000");
    }

    #[test]
    fn own_unity_row() {
        assert_recorded_conditions(SearchCriterion::Unity(1), "0014e608640002c008000000");
    }

    #[test]
    fn unity_ayame_row() {
        assert_recorded_conditions(SearchCriterion::Unity(2), "0014e608640002c010000000");
    }

    #[test]
    fn unity_sylvie_row() {
        assert_recorded_conditions(SearchCriterion::Unity(11), "0014e608640002c058000000");
    }

    /// The Unity Lists request of docs/unity-lists-observations-20261221.json:
    /// the Unity condition alone, asked of all areas.
    #[test]
    fn unity_lists_row_asks_all_areas() {
        let mut set = SearchConditionSet::default();
        set.add(SearchCriterion::Unity(1));
        assert_set_bytes(&set, TCP_SEARCH_ALL, "00640002c008000000");
    }

    #[test]
    fn linkshell_row() {
        assert_recorded_conditions(SearchCriterion::Linkshell(5), "0014e608b000000050");
    }

    #[test]
    fn linkshell_2_row() {
        assert_recorded_conditions(SearchCriterion::Linkshell2(7), "0014e6093000000070");
    }

    #[test]
    fn monstrosity_current_area_row() {
        assert_recorded_conditions(SearchCriterion::Monstrosity, "0014e608640002c006000000");
    }

    #[test]
    fn comment_exp_party_row() {
        use crate::map::search_comment::Genre;
        assert_recorded_conditions(
            SearchCriterion::Comment(Genre::ExpParty),
            "0014e6091000000100",
        );
    }

    #[test]
    fn comment_battle_content_row() {
        use crate::map::search_comment::Genre;
        assert_recorded_conditions(
            SearchCriterion::Comment(Genre::BattleContent),
            "0014e6091000000200",
        );
    }

    #[test]
    fn comment_missions_row() {
        use crate::map::search_comment::Genre;
        assert_recorded_conditions(
            SearchCriterion::Comment(Genre::MissionsAndQuests),
            "0014e6091000000300",
        );
    }

    #[test]
    fn race_elvaan_puts_race_before_the_area() {
        assert_recorded_conditions(SearchCriterion::Race(1), "0054429cc100");
    }

    #[test]
    fn country_windurst_puts_nation_before_the_area() {
        assert_recorded_conditions(SearchCriterion::Country(2), "00260a7304");
    }

    #[test]
    fn rank_five_follows_the_area_end() {
        assert_recorded_conditions(SearchCriterion::Rank(5), "0014e609041414");
    }

    #[test]
    fn master_level_three_puts_the_range_before_the_area() {
        assert_recorded_conditions(SearchCriterion::MasterLevels(3, 3), "00740c0c29cc10");
    }

    #[test]
    fn comment_item_row() {
        use crate::map::search_comment::Genre;
        assert_recorded_conditions(SearchCriterion::Comment(Genre::Item), "0014e6091000000400");
    }

    #[test]
    fn comment_linkshell_row() {
        use crate::map::search_comment::Genre;
        assert_recorded_conditions(
            SearchCriterion::Comment(Genre::Linkshell),
            "0014e6091000000500",
        );
    }

    #[test]
    fn comment_looking_for_friends_row() {
        use crate::map::search_comment::Genre;
        assert_recorded_conditions(
            SearchCriterion::Comment(Genre::LookingForFriends),
            "0014e6091000000600",
        );
    }

    #[test]
    fn comment_others_row() {
        use crate::map::search_comment::Genre;
        assert_recorded_conditions(
            SearchCriterion::Comment(Genre::Others),
            "0014e6091000000700",
        );
    }

    /// The Monstrosity region and All Areas picks, recorded from zone 230
    /// (docs/ui-reference-frames-for-open-questions-implement-084c-w302-20261225.json).
    fn assert_recorded_all_type(request: PlayerSearchRequest, recorded: &str) {
        assert!(request.fits_frame());
        let (request_type, conditions) = request.wire();
        assert_eq!(request_type, TCP_SEARCH_ALL);
        let hex: String = conditions.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, recorded);
    }

    #[test]
    fn monstrosity_current_region_row() {
        assert_recorded_all_type(
            PlayerSearchRequest::MonstrosityRegion(vec![233, 232, 231, 230]),
            "0014e90a740539c29cc10c80005800c00000",
        );
    }

    #[test]
    fn monstrosity_all_areas_row() {
        assert_recorded_all_type(
            PlayerSearchRequest::MonstrosityAllAreas,
            "00640002c006000000",
        );
    }
}
