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
        frame[off + AH_HISTORY_ROW_BUYER_OFFSET..][..buyer.len()].copy_from_slice(buyer.as_bytes());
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

const ANONYMOUS_CAPTURE: &str = include_str!("../../testdata/search/group_list_anonymous.hex");
const LEADER_SHOWN_CAPTURE: &str =
    include_str!("../../testdata/search/group_list_leader_shown.hex");
// The reference's per-connection words, read from the captured request:
// the trailer key and the plaintext `len-0x18` word.
const REFERENCE_CLIENT_KEY: u32 = 0x191A_58B7;
const REFERENCE_SEED: u32 = 0x093D_CEE2;

#[test]
fn group_list_request_matches_the_reference_bytes() {
    let (request, _) = capture(ANONYMOUS_CAPTURE);
    let mut client = SearchCrypto::new();
    let frame = client.encode_group_list_request_seeded(15, REFERENCE_CLIENT_KEY, REFERENCE_SEED);
    assert_eq!(frame, request);
}

const LINKSHELL_CAPTURE: &str = include_str!("../../testdata/search/linkshell_list_singleton.hex");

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

const AREA_CAPTURE: &str = include_str!("../../testdata/search/player_search_area.hex");
const AREA_230_CAPTURE: &str = include_str!("../../testdata/search/player_search_area_230.hex");
const WORLD_CAPTURE: &str = include_str!("../../testdata/search/player_search_world.hex");
const JOB_WAR_CAPTURE: &str = include_str!("../../testdata/search/player_search_job_war.hex");
const LEVELS_CAPTURE: &str = include_str!("../../testdata/search/player_search_levels_40_60.hex");
const JOB_LEVELS_CAPTURE: &str =
    include_str!("../../testdata/search/player_search_job_whm_levels_40_60.hex");
const SCH_CAPTURE: &str =
    include_str!("../../testdata/search/player_search_job_sch_levels_90_99.hex");
const REVERSED_CAPTURE: &str =
    include_str!("../../testdata/search/player_search_levels_reversed_60_50.hex");
const MUTE_LIST_CAPTURE: &str = include_str!("../../testdata/search/player_search_mute_list.hex");
const FIND_MEMBER_CAPTURE: &str =
    include_str!("../../testdata/search/player_search_find_member.hex");
const FIND_MEMBER_NONE_CAPTURE: &str =
    include_str!("../../testdata/search/player_search_find_member_none.hex");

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

const REGION_CAPTURE: &str = include_str!("../../testdata/search/player_search_region.hex");
const REGION_FAUREGANDI_CAPTURE: &str =
    include_str!("../../testdata/search/player_search_region_fauregandi.hex");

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
    let (_, ours, page) = replay_player_search(MUTE_LIST_CAPTURE, PlayerSearchRequest::MuteList);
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
const LINK_NAME_CAPTURE: &str = include_str!("../../testdata/search/player_search_link_name.hex");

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
    let (_, ours, page) = replay_player_search(REGION_CAPTURE, PlayerSearchRequest::Zones(zones));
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

/// Current Region from Kamihr Drifts, the longest region query: its 15 zones without Mount
/// Kamihr (282) fill the fixed frame
/// (docs/paired-readings-implement-d433-w229-20261227.json, search-current-region-request).
#[test]
fn the_longest_region_query_replays_the_reference_request() {
    const SENT: &str = "request 4c00000049584646b83104907fe14883ac72fd1c09f169de18d65766e877232c29e10388472c38c966ae20af148cb9fcf207f93e057cce566074c52909d65e745d7bce1d3b5af4f3d21733d6\nresponse ";
    let (sent, _) = capture(SENT);
    let mut reference = sent.clone();
    let mut server = LsbServer::new();
    server.decrypt(&mut reference);
    assert!(server.validate(&reference));

    let zones: Vec<u16> = [281].into_iter().chain((260..=273).rev()).collect();
    assert_eq!(zones.len(), 15);
    let request = PlayerSearchRequest::Zones(zones);
    assert!(request.fits_frame());
    let mut ours = SearchCrypto::new().encode_player_search_request_seeded(
        request,
        rd_u32(&sent, sent.len() - TRAILER_KEY_SIZE),
        rd_u32(&server.key, SERVER_KEY_SPLICE),
    );
    assert_eq!(ours.len(), sent.len());
    LsbServer::new().decrypt(&mut ours);
    let query_end = rd_u16(&reference, PLAYER_SEARCH_QUERY_END_OFFSET) as usize;
    assert_eq!(query_end, 0x33);
    assert_eq!(ours[..query_end], reference[..query_end]);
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
    include_str!("../../testdata/search/player_search_request_list.hex");
const REQUEST_LIST_EMPTY_CAPTURE: &str =
    include_str!("../../testdata/search/player_search_request_list_empty.hex");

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

const COMMENT_CAPTURE: &str = include_str!("../../testdata/search/player_comment.hex");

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
            include_str!("../../testdata/search/player_search_word_all_name_absent.hex"),
            PlayerSearchRequest::World(words(None, None, Some("Shadenative"))),
            0,
        ),
        (
            include_str!("../../testdata/search/player_search_word_all_name_prefix.hex"),
            PlayerSearchRequest::World(words(None, None, Some("sha"))),
            0,
        ),
        (
            include_str!("../../testdata/search/player_search_word_all_name_zzqq.hex"),
            PlayerSearchRequest::World(words(None, None, Some("zzqq"))),
            0,
        ),
        (
            include_str!("../../testdata/search/player_search_word_area_name_absent.hex"),
            area(words(None, None, Some("Shadenative"))),
            0,
        ),
        (
            include_str!("../../testdata/search/player_search_word_area_job_whm_name.hex"),
            area(words(Some(3), None, Some("Surveyfivn"))),
            1,
        ),
        (
            include_str!("../../testdata/search/player_search_word_all_job_whm.hex"),
            PlayerSearchRequest::World(words(Some(3), None, None)),
            1,
        ),
        (
            include_str!("../../testdata/search/player_search_word_all_levels_90_99.hex"),
            PlayerSearchRequest::World(words(None, Some((90, 99)), None)),
            1,
        ),
        (
            include_str!("../../testdata/search/player_search_word_all_job_whm_levels_90_99.hex"),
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
