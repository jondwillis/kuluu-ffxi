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
