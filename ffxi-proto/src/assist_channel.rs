//! The Assist channel: the c2s 0x0B7 moderation request, the sender rank icon
//! and the speaker tags a chat line carries.
//!
//! The layout and the icon formula are in
//! docs/assist-channel-research-20261202.md (Findings 3, 4 and 7), and the
//! reference bytes in docs/assist-mute-paired-observations-20261204.json.

/// c2s 0x0B7, the Assist channel moderation request.
pub const C2S_MODERATE: u16 = 0x0B7;

/// Name field width in the request, including its terminator.
pub const NAME_FIELD_LEN: usize = 15;
const NAME_OFFSET: usize = 6;
const TEXT_OFFSET: usize = 0x15;
/// The text the reference sends with every moderation request.
const TEXT: u8 = b' ';

/// What a moderation request asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AssistModeration {
    ThumbsUp,
    Warn,
    Mute,
    Unmute,
}

impl AssistModeration {
    pub const fn kind(self) -> u8 {
        match self {
            Self::ThumbsUp => 0x24,
            Self::Warn => 0x25,
            Self::Mute => 0x26,
            Self::Unmute => 0x27,
        }
    }
}

/// The whole c2s 0x0B7 subpacket for `name`, with `header` as its first four
/// bytes. Its size is [`SUBPACKET_LEN`].
pub fn encode_subpacket(
    header: [u8; 4],
    action: AssistModeration,
    name: &str,
) -> [u8; SUBPACKET_LEN] {
    let mut buf = [0u8; SUBPACKET_LEN];
    buf[..4].copy_from_slice(&header);
    buf[4] = action.kind();
    let bytes = name.as_bytes();
    let len = bytes.len().min(NAME_FIELD_LEN);
    buf[NAME_OFFSET..NAME_OFFSET + len].copy_from_slice(&bytes[..len]);
    buf[TEXT_OFFSET] = TEXT;
    buf
}

/// The request is 0x16 bytes plus its terminator, padded to a word.
pub const SUBPACKET_LEN: usize = 24;

/// The lowest rank icon index; an index outside the range draws this one.
pub const RANK_ICON_FIRST: u8 = 0x2F;
/// The highest rank icon index.
pub const RANK_ICON_LAST: u8 = 0x4C;
const RANK_ICON_BIAS: u8 = 0x24;

/// First private-use character that stands for a rank icon, one per index
/// from [`RANK_ICON_FIRST`].
const RANK_ICON_CHAR_BASE: u32 = 0xE100;

/// The icon of a mentor's rank and mastery rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RankIcon(u8);

impl RankIcon {
    pub fn new(mentor_rank: u8, mastery_rank: u8) -> Self {
        let index = mentor_rank
            .wrapping_mul(10)
            .wrapping_add(mastery_rank)
            .wrapping_add(RANK_ICON_BIAS);
        if (RANK_ICON_FIRST..=RANK_ICON_LAST).contains(&index) {
            Self(index)
        } else {
            Self(RANK_ICON_FIRST)
        }
    }

    /// The icon of `index`, which is also the trail byte of its pair `EF xx` in game text.
    pub fn from_index(index: u8) -> Option<Self> {
        (RANK_ICON_FIRST..=RANK_ICON_LAST)
            .contains(&index)
            .then_some(Self(index))
    }

    pub fn index(self) -> u8 {
        self.0
    }

    /// The mentor rank the index stands for, 1 upward.
    pub fn mentor_rank(self) -> u8 {
        (self.0 - RANK_ICON_BIAS - 1) / 10
    }

    /// The mastery rank the index stands for, 1 through 10.
    pub fn mastery_rank(self) -> u8 {
        (self.0 - RANK_ICON_BIAS - 1) % 10 + 1
    }

    /// The character that stands for this icon inside a line's speaker name.
    pub fn marker(self) -> char {
        char::from_u32(RANK_ICON_CHAR_BASE + u32::from(self.0 - RANK_ICON_FIRST))
            .expect("the rank icon characters are private use")
    }

    pub fn from_marker(ch: char) -> Option<Self> {
        let offset = u8::try_from((ch as u32).checked_sub(RANK_ICON_CHAR_BASE)?).ok()?;
        Self::from_index(RANK_ICON_FIRST.checked_add(offset)?)
    }
}

/// The tag in front of a game master's name.
pub const GM_TAG: &str = "[GM]";

/// The player name inside a chat line's sender: without the game master tag,
/// the rank icon and the area a yell appends.
pub fn speaker_name(sender: &str) -> &str {
    let rest = sender.strip_prefix(GM_TAG).unwrap_or(sender);
    let rest = rest
        .strip_prefix(|ch| RankIcon::from_marker(ch).is_some())
        .unwrap_or(rest);
    rest.split('[').next().unwrap_or_default()
}

/// Whether a chat line's sender carries a rank icon.
pub fn has_rank_icon(sender: &str) -> bool {
    sender.chars().any(|ch| RankIcon::from_marker(ch).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mute_request_matches_the_observed_bytes() {
        let packet = encode_subpacket(
            [0xb7, 0x0c, 0xe1, 0x04],
            AssistModeration::Mute,
            "Mutetarget",
        );
        let mut want = [0u8; SUBPACKET_LEN];
        want[..6].copy_from_slice(&[0xb7, 0x0c, 0xe1, 0x04, 0x26, 0x00]);
        want[6..16].copy_from_slice(b"Mutetarget");
        want[0x15] = 0x20;
        assert_eq!(packet, want);
    }

    #[test]
    fn each_action_has_its_kind_and_a_long_name_is_cut() {
        let kinds = [
            AssistModeration::ThumbsUp,
            AssistModeration::Warn,
            AssistModeration::Mute,
            AssistModeration::Unmute,
        ]
        .map(AssistModeration::kind);
        assert_eq!(kinds, [0x24, 0x25, 0x26, 0x27]);
        let packet = encode_subpacket([0; 4], AssistModeration::Warn, "Abcdefghijklmnopq");
        assert_eq!(&packet[6..0x15], b"Abcdefghijklmno");
        assert_eq!(packet[0x15], b' ');
    }

    #[test]
    fn the_rank_icon_index_adds_the_ranks_and_clamps() {
        assert_eq!(RankIcon::new(1, 1).index(), 0x2F);
        assert_eq!(RankIcon::new(2, 3).index(), 0x3B);
        assert_eq!(RankIcon::new(3, 10).index(), 0x4C);
        assert_eq!(RankIcon::new(4, 1).index(), 0x2F);
        assert_eq!(RankIcon::new(0, 6).index(), 0x2F);
        let icon = RankIcon::new(2, 10);
        assert_eq!((icon.mentor_rank(), icon.mastery_rank()), (2, 10));
        assert_eq!(RankIcon::from_marker(icon.marker()), Some(icon));
        assert_eq!(RankIcon::from_marker('A'), None);
    }

    #[test]
    fn a_speaker_name_drops_the_tags() {
        let marker = RankIcon::new(1, 1).marker();
        assert_eq!(speaker_name(&format!("[GM]{marker}Lobbyrone")), "Lobbyrone");
        assert_eq!(speaker_name("Daisy[SSandOria]"), "Daisy");
        assert!(has_rank_icon(&format!("{marker}Daisy")));
        assert!(!has_rank_icon("[GM]Daisy"));
    }
}
