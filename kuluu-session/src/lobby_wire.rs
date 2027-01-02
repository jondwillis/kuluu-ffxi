//! What a lobby session puts into each packet, for the two kinds of lobby
//! Kuluu talks to. LandSandBoat identifies the connection by the auth
//! server's session hash in every header
//! (vendor/server/src/login/login_helpers.cpp getHashFromPacket). Retail's
//! header field is an MD5 of the packet with that field zeroed
//! (research/XiPackets/lobby/Header.md), and packets that carry a `passwd`
//! take the PlayOnline-issued 16 bytes hashed with a rolling md5key
//! (research/XiPackets/lobby/Notes.md Passwords;
//! research/XIClient/src/XIClient/source/Network/Lobby/LobbyClient.cpp
//! rapMakeMD5 and rapGetMD5NextKey).
//! Identified binary (static read): docs/reference-citation-protocol-lobby-contracts.json.

use ffxi_proto::md5::md5;

use crate::auth_client::{AuthSession, LobbyAuthCode, LOBBY_AUTH_CODE_LEN, SESSION_HASH_LEN};

pub const HEADER_IDENTIFIER_OFFSET: usize = 0x0C;
pub const HEADER_IDENTIFIER_LEN: usize = SESSION_HASH_LEN;

/// The index of the file checksum the 0x07 select reports, and the
/// unknown0000 word of the packet (kuluu-next-g7j8.10).
pub const SELECT_DLL_HASH_INDEX: u32 = 3;

/// A PlayOnline lobby session needs the install's `FFXiMain.dll` checksum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissingFileSum;

impl std::fmt::Display for MissingFileSum {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(
            "a PlayOnline lobby needs the FFXiMain.dll checksum, and no install provided it",
        )
    }
}

impl std::error::Error for MissingFileSum {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LobbyWire {
    LandSandBoat {
        session_hash: [u8; SESSION_HASH_LEN],
        md5_key: u32,
        /// As `PlayOnline::file_sum`, or zero when no install provides it.
        file_sum: u32,
    },
    PlayOnline {
        passwd: [u8; SESSION_HASH_LEN],
        auth_code: LobbyAuthCode,
        md5_key: u32,
        /// `ffxi_dat::client_profile::ffximain_file_sum` of the install.
        file_sum: u32,
    },
}

impl LobbyWire {
    /// Only a PlayOnline session needs `file_sum`. LandSandBoat never checks
    /// the checksum that hashes it.
    pub fn for_session(auth: &AuthSession, file_sum: Option<u32>) -> Result<Self, MissingFileSum> {
        if auth.is_playonline() {
            Ok(Self::PlayOnline {
                passwd: auth.session_hash,
                auth_code: auth.auth_code,
                md5_key: 0,
                file_sum: file_sum.ok_or(MissingFileSum)?,
            })
        } else {
            Ok(Self::LandSandBoat {
                session_hash: auth.session_hash,
                md5_key: 0,
                file_sum: file_sum.unwrap_or(0),
            })
        }
    }

    pub fn is_playonline(&self) -> bool {
        matches!(self, Self::PlayOnline { .. })
    }

    pub fn auth_code(&self) -> LobbyAuthCode {
        match self {
            Self::LandSandBoat { .. } => LobbyAuthCode::NONE,
            Self::PlayOnline { auth_code, .. } => *auth_code,
        }
    }

    /// The 16 bytes the data-port 0xA1 carries at offset 12
    /// (vendor/server/src/login/data_session.cpp data_session::read_func).
    pub fn data_identifier(&self) -> [u8; SESSION_HASH_LEN] {
        match self {
            Self::LandSandBoat { session_hash, .. } => *session_hash,
            Self::PlayOnline { passwd, .. } => *passwd,
        }
    }

    /// Writes the header identifer of a complete IXFF packet.
    pub fn seal(&self, packet: &mut [u8]) {
        let field = HEADER_IDENTIFIER_OFFSET..HEADER_IDENTIFIER_OFFSET + HEADER_IDENTIFIER_LEN;
        match self {
            Self::LandSandBoat { session_hash, .. } => packet[field].copy_from_slice(session_hash),
            Self::PlayOnline { .. } => {
                packet[field.clone()].fill(0);
                let digest = md5(packet);
                packet[field].copy_from_slice(&digest);
            }
        }
    }

    /// research/XIClient LobbyClient.cpp ntLoginAnalyzePacket
    /// LOBBY_IN_LOGIN_GOOD: the 0x05 reply's key seeds the md5key, advanced once.
    pub fn on_login_good(&mut self, key: u32) {
        let (Self::PlayOnline { md5_key, .. } | Self::LandSandBoat { md5_key, .. }) = self;
        *md5_key = next_md5_key(key);
    }

    /// research/XIClient LobbyClient.cpp ntLoginAnalyzePacket advances the
    /// md5key on every 0x03, 0x0B, 0x20 and 0x23 reply.
    pub fn on_key_advancing_reply(&mut self) {
        self.step_md5_key();
    }

    fn step_md5_key(&mut self) {
        let (Self::PlayOnline { md5_key, .. } | Self::LandSandBoat { md5_key, .. }) = self;
        *md5_key = next_md5_key(*md5_key);
    }

    /// The 16 bytes that a session hashes, and the current md5key. On
    /// LandSandBoat the passwd is the MD5 of the session hash
    /// (docs/lobby-login-bytes.md).
    fn passwd_and_key(&self) -> ([u8; SESSION_HASH_LEN], u32) {
        match self {
            Self::LandSandBoat {
                session_hash,
                md5_key,
                ..
            } => (md5(session_hash), *md5_key),
            Self::PlayOnline {
                passwd, md5_key, ..
            } => (*passwd, *md5_key),
        }
    }

    /// The `passwd` field of a packet that carries one. Consumes one md5key
    /// step, as research/XIClient LobbyClient.cpp ntLoginMakePacket does after
    /// rapMakeMD5.
    pub fn next_passwd(&mut self) -> [u8; SESSION_HASH_LEN] {
        let (passwd, md5_key) = self.passwd_and_key();
        self.step_md5_key();
        passwd_field(&passwd, md5_key)
    }

    /// [`Self::next_passwd`] for a packet whose LandSandBoat passwd the
    /// reference has not been observed to fill: the field stays zero there,
    /// and the md5key still steps.
    pub fn next_playonline_passwd(&mut self) -> Option<[u8; SESSION_HASH_LEN]> {
        let field = self.next_passwd();
        self.is_playonline().then_some(field)
    }

    /// The map server's packet key is the MD5 of these 20 bytes. Call it after
    /// the 0x07: the game steps the md5key once more for the 0x0B reply and
    /// twice at each zone connect, then hashes the passwd with it
    /// (docs/map-key-seed-static-read-implement-ae58-w34-20270102.md). The
    /// local server counts the same steps
    /// (vendor/server/src/login/data_session.cpp data_session::read_func).
    pub fn map_key_seed(&self) -> [u8; 20] {
        const ZONE_CONNECT_COUNTER_STEPS: u32 = 3;
        let (passwd, md5_key) = self.passwd_and_key();
        let mut seed = [0; 20];
        seed[..SESSION_HASH_LEN].copy_from_slice(&passwd);
        seed[SESSION_HASH_LEN..].copy_from_slice(
            &md5_key
                .wrapping_add(ZONE_CONNECT_COUNTER_STEPS)
                .to_le_bytes(),
        );
        seed
    }

    /// MD5 over the authCode, the passwd field just written, the checksum
    /// index, the install's file checksum and the selected content id. The
    /// game computes the checksum at startup; its initial constant never
    /// reaches the packet (kuluu-next-g7j8.10).
    pub fn select_checksum(
        &self,
        passwd_field: &[u8; SESSION_HASH_LEN],
        ffxi_id: u32,
    ) -> [u8; SESSION_HASH_LEN] {
        let (Self::LandSandBoat { file_sum, .. } | Self::PlayOnline { file_sum, .. }) = self;
        let mut block = Vec::with_capacity(LOBBY_AUTH_CODE_LEN + SESSION_HASH_LEN + 12);
        block.extend_from_slice(&self.auth_code().0);
        block.extend_from_slice(passwd_field);
        block.extend_from_slice(&SELECT_DLL_HASH_INDEX.to_le_bytes());
        block.extend_from_slice(&file_sum.to_le_bytes());
        block.extend_from_slice(&ffxi_id.to_le_bytes());
        md5(&block)
    }
}

/// research/XIClient LobbyClient.cpp GetMD5NextKey.
fn next_md5_key(key: u32) -> u32 {
    key.wrapping_add(1)
}

/// research/XIClient LobbyClient.cpp rapMakeMD5 with the hashing bit set:
/// MD5 over the 16-byte passwd followed by the little-endian md5key.
fn passwd_field(passwd: &[u8; SESSION_HASH_LEN], md5_key: u32) -> [u8; SESSION_HASH_LEN] {
    let mut block = [0u8; SESSION_HASH_LEN + 4];
    block[..SESSION_HASH_LEN].copy_from_slice(passwd);
    block[SESSION_HASH_LEN..].copy_from_slice(&md5_key.to_le_bytes());
    md5(&block)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWD: [u8; SESSION_HASH_LEN] = [0x5A; SESSION_HASH_LEN];
    /// The November 2026 build's recorded checksum.
    const FILE_SUM: u32 = 0x74F0_058F;
    const AUTH_CODE_BYTE_MASK: u8 = 0x3C;

    fn pol_session() -> AuthSession {
        let mut code = [0u8; LOBBY_AUTH_CODE_LEN];
        for (i, b) in code.iter_mut().enumerate() {
            *b = i as u8 ^ AUTH_CODE_BYTE_MASK;
        }
        AuthSession {
            account_id: 9,
            session_hash: PASSWD,
            auth_code: LobbyAuthCode(code),
            playonline: None,
        }
    }

    fn lsb_session() -> AuthSession {
        AuthSession {
            account_id: 9,
            session_hash: PASSWD,
            auth_code: LobbyAuthCode::NONE,
            playonline: None,
        }
    }

    fn packet(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i * 7 % 251) as u8).collect()
    }

    #[test]
    fn an_lsb_seal_is_the_session_hash_verbatim() {
        let wire = LobbyWire::for_session(&lsb_session(), Some(FILE_SUM)).unwrap();
        let mut buf = packet(0x44);
        wire.seal(&mut buf);
        assert_eq!(
            &buf[HEADER_IDENTIFIER_OFFSET..HEADER_IDENTIFIER_OFFSET + 16],
            &PASSWD
        );
        assert_eq!(wire.data_identifier(), PASSWD);
        assert!(!wire.is_playonline());
    }

    /// research/XiPackets/lobby/Header.md: the identifer is the MD5 of the
    /// full packet with the identifer nulled.
    #[test]
    fn a_playonline_seal_is_the_md5_of_the_packet_with_the_field_nulled() {
        let wire = LobbyWire::for_session(&pol_session(), Some(FILE_SUM)).unwrap();
        let mut buf = packet(0x98);
        let mut nulled = buf.clone();
        nulled[HEADER_IDENTIFIER_OFFSET..HEADER_IDENTIFIER_OFFSET + 16].fill(0);
        wire.seal(&mut buf);
        assert_eq!(
            &buf[HEADER_IDENTIFIER_OFFSET..HEADER_IDENTIFIER_OFFSET + 16],
            &md5(&nulled)
        );
        assert_eq!(
            &buf[..HEADER_IDENTIFIER_OFFSET],
            &nulled[..HEADER_IDENTIFIER_OFFSET]
        );
        assert_eq!(
            &buf[HEADER_IDENTIFIER_OFFSET + 16..],
            &nulled[HEADER_IDENTIFIER_OFFSET + 16..]
        );
        assert!(wire.is_playonline());
    }

    #[test]
    fn sealing_is_idempotent_on_retail() {
        let wire = LobbyWire::for_session(&pol_session(), Some(FILE_SUM)).unwrap();
        let mut once = packet(0x58);
        wire.seal(&mut once);
        let mut twice = once.clone();
        wire.seal(&mut twice);
        assert_eq!(once, twice);
    }

    #[test]
    fn the_md5key_seeds_from_the_login_reply_and_steps_per_use() {
        let mut wire = LobbyWire::for_session(&pol_session(), Some(FILE_SUM)).unwrap();
        wire.on_login_good(0xCF75_87BB);
        let first = wire.next_passwd();
        assert_eq!(first, passwd_field(&PASSWD, 0xCF75_87BC));
        wire.on_key_advancing_reply();
        let third = wire.next_passwd();
        assert_eq!(third, passwd_field(&PASSWD, 0xCF75_87BE));
        assert_ne!(first, third);
    }

    #[test]
    fn the_md5key_wraps_rather_than_overflowing() {
        let mut wire = LobbyWire::for_session(&pol_session(), Some(FILE_SUM)).unwrap();
        wire.on_login_good(u32::MAX);
        assert_eq!(wire.next_passwd(), passwd_field(&PASSWD, 0));
    }

    #[test]
    fn lsb_map_seed_tracks_login_and_character_operations() {
        const INITIAL_COUNTER: u32 = 100;
        const SELECT_COUNTER: u32 = 106;
        const CREATED_SELECT_COUNTER: u32 = 111;
        const HASH: [u8; SESSION_HASH_LEN] = [
            0xda, 0x3e, 0x47, 0xef, 0xef, 0x64, 0x09, 0x70, 0x73, 0x0e, 0x56, 0xd1, 0xaa, 0x4a,
            0xa9, 0xc1,
        ];
        const WRAPPED_SELECT_COUNTER: u32 = 5;
        let mut wire = LobbyWire::for_session(&lsb_session(), Some(FILE_SUM)).unwrap();
        wire.on_login_good(INITIAL_COUNTER);
        wire.on_key_advancing_reply();
        let mut created = wire.clone();
        wire.next_passwd();
        let seed = wire.map_key_seed();
        assert_eq!(&seed[..SESSION_HASH_LEN], &HASH);
        assert_eq!(&seed[SESSION_HASH_LEN..], &SELECT_COUNTER.to_le_bytes());
        created.next_passwd();
        created.on_key_advancing_reply();
        created.next_passwd();
        created.on_key_advancing_reply();
        created.on_key_advancing_reply();
        created.next_passwd();
        assert_eq!(
            &created.map_key_seed()[SESSION_HASH_LEN..],
            &CREATED_SELECT_COUNTER.to_le_bytes(),
        );
        created.on_login_good(u32::MAX);
        created.on_key_advancing_reply();
        created.next_passwd();
        assert_eq!(
            &created.map_key_seed()[SESSION_HASH_LEN..],
            &WRAPPED_SELECT_COUNTER.to_le_bytes(),
        );
    }

    #[test]
    fn a_playonline_map_seed_is_the_passwd_and_the_stepped_md5key() {
        const LOGIN_KEY: u32 = 100;
        const SELECT_COUNTER: u32 = 109;
        let mut wire = LobbyWire::for_session(&pol_session(), Some(FILE_SUM)).unwrap();
        wire.on_login_good(LOGIN_KEY);
        // 0x1F, 0x20 reply, 0x24, 0x23 reply, 0x07.
        wire.next_passwd();
        wire.on_key_advancing_reply();
        wire.next_passwd();
        wire.on_key_advancing_reply();
        wire.next_passwd();
        let seed = wire.map_key_seed();
        assert_eq!(&seed[..SESSION_HASH_LEN], &PASSWD);
        assert_eq!(&seed[SESSION_HASH_LEN..], &SELECT_COUNTER.to_le_bytes());

        // The zone-connect digest is the passwd field three steps later.
        wire.on_key_advancing_reply();
        wire.on_key_advancing_reply();
        wire.on_key_advancing_reply();
        assert_eq!(md5(&seed), wire.next_passwd());
    }

    #[test]
    fn both_lobby_kinds_seed_the_map_key_alike_for_one_passwd() {
        let mut lsb = LobbyWire::for_session(&lsb_session(), Some(FILE_SUM)).unwrap();
        let mut pol = LobbyWire::PlayOnline {
            passwd: md5(&PASSWD),
            auth_code: LobbyAuthCode::NONE,
            md5_key: 0,
            file_sum: FILE_SUM,
        };
        for wire in [&mut lsb, &mut pol] {
            wire.on_login_good(u32::MAX - 1);
            wire.next_passwd();
        }
        assert_eq!(lsb.map_key_seed(), pol.map_key_seed());
    }

    #[test]
    fn lsb_hashes_the_session_hash_digest_as_its_passwd() {
        let mut wire = LobbyWire::for_session(&lsb_session(), Some(FILE_SUM)).unwrap();
        wire.on_login_good(1);
        assert_eq!(wire.next_passwd(), passwd_field(&md5(&PASSWD), 2));
        assert_eq!(wire.next_playonline_passwd(), None);
        assert_eq!(wire.next_passwd(), passwd_field(&md5(&PASSWD), 4));
        assert_eq!(wire.auth_code(), LobbyAuthCode::NONE);
    }

    #[test]
    fn the_select_checksum_binds_the_auth_code_passwd_and_content_id() {
        let session = pol_session();
        let wire = LobbyWire::for_session(&session, Some(FILE_SUM)).unwrap();
        let field = [0x11u8; SESSION_HASH_LEN];
        let sum = wire.select_checksum(&field, 0x0001_0203);

        let mut block = Vec::new();
        block.extend_from_slice(&session.auth_code.0);
        block.extend_from_slice(&field);
        block.extend_from_slice(&SELECT_DLL_HASH_INDEX.to_le_bytes());
        block.extend_from_slice(&FILE_SUM.to_le_bytes());
        block.extend_from_slice(&0x0001_0203u32.to_le_bytes());
        assert_eq!(sum, md5(&block));

        assert_ne!(sum, wire.select_checksum(&field, 0x0001_0204));
        assert_ne!(sum, wire.select_checksum(&[0x12; 16], 0x0001_0203));
    }

    #[test]
    fn only_a_playonline_session_requires_the_file_sum() {
        assert_eq!(
            LobbyWire::for_session(&pol_session(), None),
            Err(MissingFileSum)
        );
        assert!(LobbyWire::for_session(&lsb_session(), None).is_ok());
    }
}
