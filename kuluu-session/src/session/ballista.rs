//! s2c 0x0E6 Ballista Scout answer: one chat-log line per packet, with its
//! words read from the install's tables at run time.

use super::treasure::SysMesResolver;
use crate::state::{ChatChannel, ChatLine};
use ffxi_dat::menu_text::{
    MenuTextTable, COMPASS_FIRST_ENTRY, COMPASS_WORD_FILE_ID, NOTICE_MESSAGE_FILE_ID,
    NOTICE_NO_ROOKS_NEARBY,
};
use ffxi_dat::xistring::{ballista_text, XiStringTable, BALLISTA_TEXT_FILE_ID};
use ffxi_proto::decode::{BallistaScout, COMPASS_POINTS};

/// Chat-log mode of both Scout lines (the echo mode).
const SCOUT_LOG_MODE: u8 = 0x79;

/// The strings the Scout line is made of.
pub(super) struct BallistaText {
    nearest: String,
    none: String,
    compass: Vec<String>,
}

impl BallistaText {
    /// `None` unless the install has all three tables and the format has a
    /// number field and a word field.
    pub(super) fn open(root: &ffxi_dat::DatRoot) -> Option<Self> {
        let nearest =
            XiStringTable::open(root, BALLISTA_TEXT_FILE_ID)?.text(ballista_text::NEAREST_ROOK)?;
        let notices = MenuTextTable::open_from_root(root, NOTICE_MESSAGE_FILE_ID);
        let none = notices.get(NOTICE_NO_ROOKS_NEARBY)?.to_string();
        let words = MenuTextTable::open_from_root(root, COMPASS_WORD_FILE_ID);
        let compass = (0..COMPASS_POINTS as u16)
            .map(|i| words.get(COMPASS_FIRST_ENTRY + i).map(str::to_string))
            .collect::<Option<Vec<_>>>()?;
        Self::new(nearest, none, compass)
    }

    pub(super) fn new(nearest: String, none: String, compass: Vec<String>) -> Option<Self> {
        (nearest.contains("%d")
            && nearest.contains("%s")
            && !none.is_empty()
            && compass.len() == COMPASS_POINTS)
            .then_some(Self {
                nearest,
                none,
                compass,
            })
    }

    /// The line for a Scout answer. `player` is the local player's server
    /// X and Z, `None` before the player actor exists.
    pub(super) fn line(&self, scout: &BallistaScout, player: Option<(f32, f32)>) -> ChatLine {
        let text = match player.filter(|_| scout.has_rook()) {
            Some(from) => self
                .nearest
                .replacen("%d", &scout.display_distance().to_string(), 1)
                .replacen("%s", &self.compass[scout.compass_index(from)], 1),
            None => self.none.clone(),
        };
        ChatLine::plain(
            ChatChannel::GameMessage {
                log_mode: Some(SCOUT_LOG_MODE),
            },
            "",
            text,
        )
    }
}

impl SysMesResolver {
    /// The message an s2c 0x0C9 record asks for, with its five parameters in
    /// both parameter arrays as s2c 0x053 fills them.
    pub(super) fn check_ballista_lines(
        &mut self,
        check: &ffxi_proto::decode::BallistaCheck,
    ) -> Vec<ChatLine> {
        let Some(message) = check.printed_message() else {
            return Vec::new();
        };
        let mut params = ffxi_dat::sysmes::SysMesParams::default();
        for (slot, &value) in check.params.iter().enumerate() {
            params.b_numbers[slot] = i64::from(value);
            params.e_numbers[slot] = i64::from(value);
        }
        self.table()
            .and_then(|t| t.message(message as usize, &params))
            .map(|line| super::treasure::chat_lines(&line))
            .unwrap_or_default()
    }

    /// `None` without the install's tables, so a missing install prints
    /// nothing rather than invented words.
    pub(super) fn ballista_line(
        &mut self,
        scout: &BallistaScout,
        player: Option<(f32, f32)>,
    ) -> Option<ChatLine> {
        self.ballista_text().map(|t| t.line(scout, player))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORDS: [&str; 16] = [
        "N", "NNE", "NE", "ENE", "E", "ESE", "SE", "SSE", "S", "SSW", "SW", "WSW", "W", "WNW",
        "NW", "NNW",
    ];

    fn text() -> BallistaText {
        BallistaText::new(
            "The nearest Rook is %d[Ym], dir: %s.".into(),
            "There are no Rooks nearby.".into(),
            WORDS.iter().map(|w| w.to_string()).collect(),
        )
        .unwrap()
    }

    fn scout(unique: u32, pos: [f32; 3]) -> BallistaScout {
        BallistaScout {
            rook_unique_no: unique,
            rook_pos: pos,
            distance: 25.0,
        }
    }

    #[test]
    fn message_219_prints_once_with_the_five_counts() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut sysmes = SysMesResolver::new(Some(std::sync::Arc::new(root)));
        let check = ffxi_proto::decode::BallistaCheck {
            chevron_count: 12,
            chevron_flags: 3,
            team: 2,
            message_no: 219,
            params: [1, 2, 3, 4, 5],
        };
        let lines = sysmes.check_ballista_lines(&check);
        assert!(lines.iter().all(|l| l.channel
            == ChatChannel::GameMessage {
                log_mode: Some(121)
            }));
        let text = lines
            .iter()
            .map(|l| l.text.clone())
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(text.matches("Chevrons earned").count(), 1, "{text}");
        assert!(
            text.contains("Gold: 1 Mythril: 2 Silver: 3 Bronze: 4 Job: 5"),
            "{text}"
        );
        assert!(sysmes
            .check_ballista_lines(&ffxi_proto::decode::BallistaCheck {
                chevron_flags: 1,
                ..check
            })
            .is_empty());
    }

    #[test]
    fn rook_east_and_north_of_the_player() {
        let t = text();
        let east = t.line(&scout(1, [-569.0, -7.76, -442.0]), Some((-594.0, -442.0)));
        assert_eq!(east.text, "The nearest Rook is 23[Ym], dir: E.");
        assert_eq!(
            east.channel,
            ChatChannel::GameMessage {
                log_mode: Some(0x79)
            }
        );
        let north = t.line(&scout(1, [-594.0, -7.76, -417.0]), Some((-594.0, -442.0)));
        assert_eq!(north.text, "The nearest Rook is 23[Ym], dir: N.");
        let here = t.line(&scout(1, [-594.0, 0.0, -442.0]), Some((-594.0, -442.0)));
        assert_eq!(here.text, "The nearest Rook is 23[Ym], dir: N.");
    }

    #[test]
    fn no_rook_or_no_player_prints_the_notice() {
        let t = text();
        let none = t.line(&scout(0, [0.0; 3]), Some((0.0, 0.0)));
        assert_eq!(none.text, "There are no Rooks nearby.");
        let no_actor = t.line(&scout(1, [25.0, 0.0, 0.0]), None);
        assert_eq!(no_actor.text, "There are no Rooks nearby.");
    }

    #[test]
    fn an_incomplete_table_prints_nothing() {
        assert!(BallistaText::new("no fields".into(), "x".into(), vec![]).is_none());
    }
}
