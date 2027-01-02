//! The Config > Chat Filters gate of battle results and canned emote lines, shared by
//! chat admission and popups.
//!
//! The reference drops a battle result before it prints when the row for the
//! result's category is ON (docs/chat-filter-option-words.md). Lines already in
//! the log stay. [`ChatFilterPolicy`] holds the filter words the server reports
//! through 0x0B4 and the host publishes; [`BattleMessageFilter`] derives the
//! actor-relation class from the scene snapshot, maps `(class, message id)` to a
//! row mask through the tables in [`crate::battle_tables`], and tests the
//! words. A hit hides both the popup and the log line.
//!
//! Lines without decoded result metadata fall back to the log mode the session
//! derives from the actor relation (`kuluu-session` `battle_log_mode`). Observed
//! hides, stored in docs/chat-filter-retry-paired-observations-20261201.json case
//! A_battle_categories, docs/chat-filters-damage-matrix-paired-observations-20261202.json
//! B-party-rows and docs/weapon-skill-damage-battle-filters-paired-observations-20261202.json
//! B-party-evade-row22, and the survey-485f-w36 trial on kuluu-next-fljh:
//!
//! | Log mode | Line | Row |
//! | --- | --- | --- |
//! | 20 | own hit | Attacks by you (B6) |
//! | 21 | own miss | Missed attacks by you (B7) |
//! | 29 | miss on you | Attacks you evade (B8) |
//! | 28 | hit on you | Damage you take (B9) |
//! | 25 | party member hit | Attacks by party (B14) |
//! | 26 | party member miss | Missed attacks by party (B15) |
//! | 33 | miss on a party member | Attacks evaded by party (B16) |
//! | 32 | hit on a party member | Damage taken by party (B17) |
//! | 40, other PC | hit by a character outside the party | Attacks by others (B28) |
//! | 40, monster | monster hit on a character outside the party | Damage taken by others (C1) |
//! | 41, other PC | miss by a character outside the party | Missed attacks by others (B29) |
//! | 41, monster | monster miss on a character outside the party | Attacks evaded by others (C0) |
//! | 31, own | the result of the player's own healing spell on the player | Special action effects on/by you (B5) |
//! | 52, own | the player's starts-casting line | Special actions started on/by you (B4) |
//! | 52, other PC | starts-casting by a character outside the party | Special actions started on/by others (C3) |
//! | 65, own | the player's "uses <ability> on" line | Special action effects on/by you (B5) |
//! | 65, other PC | ability use by a character outside the party | Special action effects on/by others (C2) |
//! | 40, NPC | hit between entities unrelated to the player | Attacks by NPCs (B11) |
//! | 41, NPC | miss between entities unrelated to the player | Missed attacks by NPCs (B12) |
//! | 110, NPC | an NPC readies a skill | Special actions started on/by NPCs (B25) |
//! | 112, NPC | the effect line of an NPC skill | Special action effects on/by NPCs (B10) |
//! | 168, 177 | alliance member starts casting; monster readies at one | Special actions started on/by allies (B24) |
//! | 174 | monster skill effect on an alliance member | Special action effects on/by allies (B18) |
//! | 163 | alliance member hit or cast | Attacks by allies (B19) |
//! | 164 | alliance member miss | Missed attacks by allies (B20) |
//! | 181, 186 | monster misses an alliance member | Attacks evaded by allies (B21) |
//! | 185 | monster damage on an alliance member | Damage taken by allies (B22) |
//! | 210 | trust speech | Messages from alter egos (C17) |
//!
//! The mode 40 and 41 rows are the bits in implement-ec11-w6's notes on
//! kuluu-next-fljh (docs/chat-filters-paired-observations-20261202.json
//! case reference_OFF/ON for others). The mode 52 and 65 rows are from
//! docs/config-chat-filters-paired-observations-w78-20261203.json (own and
//! other player's Provoke) and docs/config-chat-filters-foes-w99-20261203.json
//! (starts-casting by another player). Not consumed: party, foes,
//! started and effect rows, lots and synthesis. Those rows have
//! source-derived but unobserved selectors only. The NPC rows are from
//! docs/config-chat-filters-npc-rows-paired-observations-survey-67d9-p74-20261205.json
//! and the allies rows from
//! docs/config-chat-filters-alliance-row43-paired-observations-survey-67d9-p75-20261205.json.

use bevy::prelude::*;
use kuluu_snapshot::{
    ActorRelation, BattleResultMeta, ChatChannel, ChatLine, EntityKind, SceneSnapshot,
};

use crate::battle_tables::{CLASS_FILTER_MASKS, ROLE_TABLE};

/// The filter words as the server holds them: `[chatfilters_1, chatfilters_2]`.
/// Absent while no character is in the world.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ChatFilterPolicy {
    pub words: Option<[u32; 2]>,
}

impl ChatFilterPolicy {
    /// The words that govern new lines: the server words in the snapshot, else
    /// the host's publication.
    pub fn effective_words(&self, snapshot: &SceneSnapshot) -> Option<[u32; 2]> {
        snapshot.chat_filter_words.or(self.words)
    }

    /// The shared battle-result filter for `snapshot`.
    pub fn filter(&self, snapshot: &SceneSnapshot) -> BattleMessageFilter {
        BattleMessageFilter::from_snapshot(self.effective_words(snapshot), snapshot)
    }

    /// True when `line` is a battle or emote line whose row is ON, using the exact
    /// reference tables when the line carries decoded result metadata and the
    /// observed mode table otherwise.
    pub fn hides_with_filter(&self, line: &ChatLine, filter: &BattleMessageFilter) -> bool {
        match line.battle {
            Some(meta) => filter.hides(&meta),
            None => hides_line_with_words(line, filter.words(), filter.system_level()),
        }
    }

    /// True when `line` is a battle line whose row is ON by its log mode.
    pub fn hides(&self, line: &ChatLine) -> bool {
        hides_line_with_words(line, self.words, 0)
    }

    /// True when `line` is a client-authored notice that the System level
    /// hides, such as "Equipment removed." Other client-authored lines stay.
    pub fn hides_local_notice(line: &ChatLine, system: u8) -> bool {
        hides_system_notice(line, system)
    }
}

/// Where the System level sits in the config word (the first word of c2s
/// 0x0DB, not a filter word): a 2-bit value at bits 11 and 12, which the Chat
/// Filters page shows as three linked rows.
pub const SYSTEM_LEVEL_SHIFT: u32 = 11;
pub const SYSTEM_LEVEL_MASK: u32 = 3 << SYSTEM_LEVEL_SHIFT;

/// The System level the config word sets, 0 to 3. A missing word is level 0.
pub fn system_level(config_word: Option<u32>) -> u8 {
    config_word.map_or(0, |word| {
        ((word & SYSTEM_LEVEL_MASK) >> SYSTEM_LEVEL_SHIFT) as u8
    })
}

/// The log mode of the "<name> examines you." notice. The reference hides it
/// from System level 1 (docs/two-client-party-filter-paired-observations-20261128.json).
const EXAMINE_LOG_MODE: u8 = 208;

/// The log mode of the "Equipment removed." notice and of the seller's bazaar
/// browse and leave lines. The System level, not the mode, decides each one.
const SYSTEM_NOTICE_LOG_MODE: u8 = 121;

/// The lowest System level that hides a mode-121 system notice, or `None` for
/// any other mode-121 line such as a dice roll or an item find. The reference
/// hides "Equipment removed." from Lv. 1 and the bazaar browse and leave lines
/// from Lv. 2.
fn system_notice_level(text: &str) -> Option<u8> {
    const EQUIPMENT_REMOVED: &str = "Equipment removed.";
    const BAZAAR_BROWSE: &str = " begins to browse the merchandise in your bazaar.";
    const BAZAAR_LEAVE: &str = " leaves your bazaar.";
    if text == EQUIPMENT_REMOVED {
        Some(1)
    } else if text.ends_with(BAZAAR_BROWSE) || text.ends_with(BAZAAR_LEAVE) {
        Some(2)
    } else {
        None
    }
}

/// Whether the System level hides this mode-121 notice.
fn hides_system_notice(line: &ChatLine, system: u8) -> bool {
    matches!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(SYSTEM_NOTICE_LOG_MODE)
        }
    ) && system_notice_level(&line.text).is_some_and(|level| system >= level)
}

/// The `chatfilters_1` bit of the Emotes row (docs/chat-filter-option-words.md,
/// row 9). The reference tests it where it prints a canned emote, so zone
/// narration of log mode 15 stays, although it takes the Emotes colour and
/// window (static reading, `FFXiMain.dll` 30261102_0 VA 0x100A0AD6).
const EMOTE_ROW_BIT: u32 = 3;

/// The observed log-mode row table, for lines without decoded result metadata.
fn hides_line_with_words(line: &ChatLine, words: Option<[u32; 2]>, system: u8) -> bool {
    if matches!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(EXAMINE_LOG_MODE)
        }
    ) {
        return system >= 1;
    }
    if hides_system_notice(line, system) {
        return true;
    }
    // A canned emote has no sender. `/em` free text has one, and the reference
    // was not observed filtering it.
    if line.channel == ChatChannel::Emote {
        return line.sender.is_empty()
            && words.is_some_and(|[low, _]| low & (1 << EMOTE_ROW_BIT) != 0);
    }
    let (
        Some([low, high]),
        ChatChannel::GameMessage {
            log_mode: Some(mode),
        },
    ) = (words, line.channel)
    else {
        return false;
    };
    match battle_row_bit(mode, line.relation) {
        Some(RowBit::Low(bit)) => low & (1 << bit) != 0,
        Some(RowBit::High(bit)) => high & (1 << bit) != 0,
        None => false,
    }
}

/// The eleven actor-relation classes of the reference result gate. The index
/// selects the class's filter mask array in [`CLASS_FILTER_MASKS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BattleRelationClass {
    /// The source is the local player or their pet (class 0).
    SourceYouOrPet,
    /// The target is the local player or their pet (class 1).
    TargetYouOrPet,
    /// A party member or their pet acts (class 2).
    PartySource,
    /// A party member or their pet is acted on (class 3).
    PartyTarget,
    /// An alliance member or their pet acts (class 4).
    AllianceSource,
    /// An alliance member or their pet is acted on (class 5).
    AllianceTarget,
    /// A monster claimed by the player's party acts (class 6).
    ClaimedMonsterSource,
    /// A monster claimed by the player's party is acted on (class 7).
    ClaimedMonsterTarget,
    /// A player character outside the party acts (class 8).
    OtherPcSource,
    /// A player character outside the party is acted on (class 9).
    OtherPcTarget,
    /// Neither side fits another class, such as an NPC or unclaimed monster (class 10).
    Fallback,
}

impl BattleRelationClass {
    /// The class's index in the reference pointer table.
    pub const fn index(self) -> usize {
        match self {
            Self::SourceYouOrPet => 0,
            Self::TargetYouOrPet => 1,
            Self::PartySource => 2,
            Self::PartyTarget => 3,
            Self::AllianceSource => 4,
            Self::AllianceTarget => 5,
            Self::ClaimedMonsterSource => 6,
            Self::ClaimedMonsterTarget => 7,
            Self::OtherPcSource => 8,
            Self::OtherPcTarget => 9,
            Self::Fallback => 10,
        }
    }
}

/// One actor's facts the relation classifier reads.
#[derive(Debug, Clone, Copy)]
struct ActorFacts {
    id: u32,
    act_index: u16,
    kind: EntityKind,
    claim_id: u32,
}

/// The shared battle-result gate: derives the actor-relation class from the
/// scene snapshot and tests the result's message row against the 0x0B4
/// chat-filter words. A hit hides both the popup and the log line.
#[derive(Debug, Clone, Default)]
pub struct BattleMessageFilter {
    words: Option<[u32; 2]>,
    system_level: u8,
    self_id: Option<u32>,
    self_act_index: Option<u16>,
    own_party_no: Option<u8>,
    party: Vec<(u32, u8)>,
    actors: Vec<ActorFacts>,
    pet_masters: Vec<(u16, u16)>,
    self_pet_targid: Option<u16>,
}

impl BattleMessageFilter {
    /// Builds the filter for one snapshot and word pair.
    pub fn from_snapshot(words: Option<[u32; 2]>, snapshot: &SceneSnapshot) -> Self {
        let self_id = snapshot.self_char_id.filter(|&id| id != 0);
        let self_act_index = snapshot
            .entities
            .iter()
            .find(|e| Some(e.id) == self_id)
            .map(|e| e.act_index);
        let own_party_no = snapshot
            .party
            .iter()
            .find(|m| Some(m.id) == self_id)
            .map(|m| m.party_no)
            .filter(|&no| no != ffxi_proto::decode::NO_PARTY);
        Self {
            words,
            system_level: system_level(snapshot.config_word),
            self_id,
            self_act_index,
            own_party_no,
            party: snapshot.party.iter().map(|m| (m.id, m.party_no)).collect(),
            actors: snapshot
                .entities
                .iter()
                .map(|e| ActorFacts {
                    id: e.id,
                    act_index: e.act_index,
                    kind: e.kind,
                    claim_id: e.claim_id,
                })
                .collect(),
            pet_masters: snapshot
                .entity_masters
                .iter()
                .map(|m| (m.act_index, m.master_act_index))
                .collect(),
            self_pet_targid: snapshot.self_pet_targid,
        }
    }

    /// The System level from the config word, 0 to 3.
    pub fn system_level(&self) -> u8 {
        self.system_level
    }

    /// The filter words the filter tests.
    pub fn words(&self) -> Option<[u32; 2]> {
        self.words
    }

    fn actor(&self, id: u32) -> Option<&ActorFacts> {
        self.actors.iter().find(|a| a.id == id)
    }

    /// A pet or charmed monster of the local player. The reference matches the
    /// player's pet index against any non-character, whatever its kind
    /// (docs/chat-filters-npc-rows-battle-source-runsheet-survey-67d9-w32-20261205.md).
    fn is_own_pet(&self, id: u32) -> bool {
        let Some(actor) = self.actor(id) else {
            return false;
        };
        if actor.kind == EntityKind::Pc {
            return false;
        }
        if self.self_pet_targid == Some(actor.act_index) {
            return true;
        }
        self.self_act_index.is_some_and(|self_act| {
            self.pet_masters
                .iter()
                .any(|&(pet, master)| pet == actor.act_index && master == self_act)
        })
    }

    /// The character that owns `id`, when `id` is a pet or charmed monster.
    fn master_of(&self, id: u32) -> Option<u32> {
        let pet = self.actor(id).filter(|a| a.kind != EntityKind::Pc)?;
        let &(_, master) = self
            .pet_masters
            .iter()
            .find(|(index, _)| *index == pet.act_index)?;
        self.actors
            .iter()
            .find(|a| a.kind == EntityKind::Pc && a.act_index == master)
            .map(|a| a.id)
    }

    /// `id` is a party member or a party member's pet.
    fn is_party_side(&self, id: u32) -> bool {
        self.is_party(id) || self.master_of(id).is_some_and(|m| self.is_party(m))
    }

    /// `id` is an alliance member or an alliance member's pet.
    fn is_ally_side(&self, id: u32) -> bool {
        self.is_ally(id) || self.master_of(id).is_some_and(|m| self.is_ally(m))
    }

    fn party_no_of(&self, id: u32) -> Option<u8> {
        if id == 0 {
            return None;
        }
        self.party
            .iter()
            .find(|(member, _)| *member == id)
            .map(|(_, no)| *no)
            .filter(|&no| no != ffxi_proto::decode::NO_PARTY)
    }

    fn is_party(&self, id: u32) -> bool {
        let Some(no) = self.party_no_of(id) else {
            return false;
        };
        self.own_party_no.is_none_or(|own| no == own)
    }

    fn is_ally(&self, id: u32) -> bool {
        self.party_no_of(id).is_some() && !self.is_party(id)
    }

    fn is_claimed_monster(&self, id: u32) -> bool {
        let Some(actor) = self.actor(id) else {
            return false;
        };
        actor.kind == EntityKind::Mob
            && actor.claim_id != 0
            && (Some(actor.claim_id) == self.self_id || self.is_party(actor.claim_id))
    }

    fn is_other_pc(&self, id: u32) -> bool {
        Some(id) != self.self_id
            && self
                .actor(id)
                .is_some_and(|actor| actor.kind == EntityKind::Pc)
    }

    /// The reference relation class of a result from `source_id` to `target_id`.
    pub fn relation_class(&self, source_id: u32, target_id: u32) -> BattleRelationClass {
        if Some(target_id) == self.self_id || self.is_own_pet(target_id) {
            return BattleRelationClass::TargetYouOrPet;
        }
        if Some(source_id) == self.self_id || self.is_own_pet(source_id) {
            return BattleRelationClass::SourceYouOrPet;
        }
        if self.is_party_side(source_id) {
            return BattleRelationClass::PartySource;
        }
        if self.is_party_side(target_id) {
            return BattleRelationClass::PartyTarget;
        }
        if self.is_ally_side(source_id) {
            return BattleRelationClass::AllianceSource;
        }
        if self.is_ally_side(target_id) {
            return BattleRelationClass::AllianceTarget;
        }
        if self.is_claimed_monster(source_id) {
            return BattleRelationClass::ClaimedMonsterSource;
        }
        if self.is_claimed_monster(target_id) {
            return BattleRelationClass::ClaimedMonsterTarget;
        }
        if self.is_other_pc(source_id) {
            return BattleRelationClass::OtherPcSource;
        }
        if self.is_other_pc(target_id) {
            return BattleRelationClass::OtherPcTarget;
        }
        BattleRelationClass::Fallback
    }

    /// The reference row mask of `(class, message_id)`. Bits 30..31 select
    /// word B (0) or C (1); bits 0..29 are the mask within that word.
    pub fn mask_for(class: BattleRelationClass, message_id: u16) -> Option<u32> {
        let role = *ROLE_TABLE.get(message_id as usize)?;
        CLASS_FILTER_MASKS[class.index()]
            .get(role as usize)
            .copied()
    }

    /// True when the 0x0B4 words hide this result from both outputs.
    pub fn hides(&self, meta: &BattleResultMeta) -> bool {
        let Some(words) = self.words else {
            return false;
        };
        let class = self.relation_class(meta.source_id, meta.target_id);
        let Some(mask) = Self::mask_for(class, meta.message_id) else {
            return false;
        };
        let word = (mask >> 30) as usize;
        let bit = mask & 0x3fff_ffff;
        word < 2 && bit != 0 && words[word] & bit != 0
    }
}

/// A row's bit in the first word (B) or the second word (C).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowBit {
    Low(u32),
    High(u32),
}

/// The bit of the row that governs a battle log mode and actor relation.
const fn battle_row_bit(log_mode: u8, relation: Option<ActorRelation>) -> Option<RowBit> {
    Some(match (log_mode, relation) {
        (20, _) => RowBit::Low(6),
        (21, _) => RowBit::Low(7),
        (29, _) => RowBit::Low(8),
        (28, _) => RowBit::Low(9),
        (25, _) => RowBit::Low(14),
        (26, _) => RowBit::Low(15),
        (33, _) => RowBit::Low(16),
        (32, _) => RowBit::Low(17),
        (40, Some(ActorRelation::OtherPc)) => RowBit::Low(28),
        (40, Some(ActorRelation::MonsterOnOther)) => RowBit::High(1),
        (41, Some(ActorRelation::OtherPc)) => RowBit::Low(29),
        (41, Some(ActorRelation::MonsterOnOther)) => RowBit::High(0),
        (31, None) => RowBit::Low(5),
        (52, None) => RowBit::Low(4),
        (110, Some(ActorRelation::Npc)) => RowBit::Low(25),
        (112, Some(ActorRelation::Npc)) => RowBit::Low(10),
        (40, Some(ActorRelation::Npc)) => RowBit::Low(11),
        (41, Some(ActorRelation::Npc)) => RowBit::Low(12),
        (168 | 177, _) => RowBit::Low(24),
        (174, _) => RowBit::Low(18),
        (163, _) => RowBit::Low(19),
        (164, _) => RowBit::Low(20),
        (181 | 186, _) => RowBit::Low(21),
        (185, _) => RowBit::Low(22),
        (52, Some(ActorRelation::OtherPc)) => RowBit::High(3),
        (65, None) => RowBit::Low(5),
        (65, Some(ActorRelation::OtherPc)) => RowBit::High(2),
        (210, _) => RowBit::High(17),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(log_mode: Option<u8>) -> ChatLine {
        ChatLine {
            channel: ChatChannel::GameMessage { log_mode },
            ..Default::default()
        }
    }

    fn related(log_mode: u8, relation: ActorRelation) -> ChatLine {
        ChatLine {
            relation: Some(relation),
            ..line(Some(log_mode))
        }
    }

    fn words(low: u32, high: u32) -> ChatFilterPolicy {
        ChatFilterPolicy {
            words: Some([low, high]),
        }
    }

    fn policy(low: u32) -> ChatFilterPolicy {
        ChatFilterPolicy {
            words: Some([low, 0]),
        }
    }

    #[test]
    fn the_emotes_row_leaves_zone_narration() {
        let words = Some([1 << EMOTE_ROW_BIT, 0]);
        let emote = ChatLine {
            channel: ChatChannel::Emote,
            ..Default::default()
        };
        assert!(hides_line_with_words(&emote, words, 0));
        assert!(!hides_line_with_words(&line(Some(15)), words, 0));
    }

    #[test]
    fn system_level_one_hides_the_examine_notice_and_keeps_other_system_lines() {
        let examine = line(Some(EXAMINE_LOG_MODE));
        let hides = |line: &ChatLine, level: u8| hides_line_with_words(line, None, level);
        assert!(!hides(&examine, 0));
        assert!(hides(&examine, 1));
        assert!(hides(&examine, 3));
        assert!(!hides(&line(Some(121)), 3));
        assert_eq!(system_level(Some(3 << SYSTEM_LEVEL_SHIFT)), 3);
        assert_eq!(system_level(None), 0);
    }

    #[test]
    fn system_levels_hide_equipment_removed_from_one_and_bazaar_notices_from_two() {
        let notice = |text: &str| ChatLine {
            text: text.into(),
            ..line(Some(SYSTEM_NOTICE_LOG_MODE))
        };
        let removed = notice("Equipment removed.");
        let browse = notice("Surveynat begins to browse the merchandise in your bazaar.");
        let leave = notice("Surveynat leaves your bazaar.");
        let hides = |line: &ChatLine, level: u8| hides_line_with_words(line, None, level);
        for line in [&removed, &browse, &leave] {
            assert!(!hides(line, 0));
        }
        assert!(hides(&removed, 1));
        assert!(!hides(&browse, 1));
        assert!(!hides(&leave, 1));
        for level in [2, 3] {
            assert!(hides(&removed, level));
            assert!(hides(&browse, level));
            assert!(hides(&leave, level));
        }
        // Other mode-121 lines, and the same text in another mode, stay.
        assert!(!hides(&notice("Surveynat rolls 5!"), 3));
        assert!(!hides(
            &ChatLine {
                text: "Equipment removed.".into(),
                ..line(Some(120))
            },
            3
        ));
    }

    #[test]
    fn the_own_rows_hide_only_their_own_modes() {
        let rows_on = policy(0b111 << 6);
        for mode in [20, 21, 29] {
            assert!(rows_on.hides(&line(Some(mode))), "mode {mode}");
        }
        assert!(!rows_on.hides(&line(Some(28))), "damage you take stays");
        assert!(!rows_on.hides(&line(Some(32))), "party lines stay");
        assert!(!rows_on.hides(&line(None)));
        assert!(!rows_on.hides(&ChatLine::default()));
    }

    #[test]
    fn the_party_rows_map_to_their_observed_modes() {
        for (mode, bit) in [(25, 14), (26, 15), (33, 16), (32, 17), (28, 9)] {
            assert!(policy(1 << bit).hides(&line(Some(mode))), "mode {mode}");
            assert!(!policy(!(1 << bit)).hides(&line(Some(mode))), "mode {mode}");
        }
    }

    #[test]
    fn row_52_alone_hides_trust_speech() {
        let speech = line(Some(210));
        assert!(words(0, 1 << 17).hides(&speech));
        assert!(!words(!0, !(1 << 17)).hides(&speech));
        assert!(!words(0, 1 << 17).hides(&line(Some(20))));
    }

    #[test]
    fn no_words_admit_every_line() {
        assert!(!ChatFilterPolicy::default().hides(&line(Some(20))));
    }

    #[test]
    fn only_the_first_word_governs_battle_rows() {
        let high_only = ChatFilterPolicy {
            words: Some([0, u32::MAX]),
        };
        assert!(!high_only.hides(&line(Some(20))));
    }

    #[test]
    fn each_others_row_hides_only_its_mode_and_relation() {
        use ActorRelation::{MonsterOnOther as Mob, OtherPc as Pc};
        // (mode, relation, first word, second word) of rows 38, 41, 39 and 40.
        let rows = [
            (40, Pc, 1 << 28, 0),
            (40, Mob, 0, 1 << 1),
            (41, Pc, 1 << 29, 0),
            (41, Mob, 0, 1 << 0),
        ];
        for (mode, relation, low, high) in rows {
            let hit = related(mode, relation);
            assert!(words(low, high).hides(&hit), "mode {mode} {relation:?}");
            assert!(
                !words(!low, !high).hides(&hit),
                "mode {mode} {relation:?} OFF"
            );
            for (other_mode, other_relation, ..) in rows {
                if (other_mode, other_relation) != (mode, relation) {
                    let other = related(other_mode, other_relation);
                    assert!(!words(low, high).hides(&other), "{mode} hides {other_mode}");
                }
            }
        }
    }

    #[test]
    fn modes_40_and_41_without_a_relation_are_admitted() {
        assert!(!words(u32::MAX, u32::MAX).hides(&line(Some(40))));
        assert!(!words(u32::MAX, u32::MAX).hides(&line(Some(41))));
    }

    #[test]
    fn the_special_action_rows_split_the_players_lines_from_another_characters() {
        use ActorRelation::OtherPc;
        // (mode, relation, first word, second word) of rows 12, 13, 36 and 37.
        let rows = [
            (52, None, 1 << 4, 0),
            (65, None, 1 << 5, 0),
            (52, Some(OtherPc), 0, 1 << 3),
            (65, Some(OtherPc), 0, 1 << 2),
        ];
        let at = |mode, relation: Option<ActorRelation>| ChatLine {
            relation,
            ..line(Some(mode))
        };
        for (mode, relation, low, high) in rows {
            let hit = at(mode, relation);
            assert!(words(low, high).hides(&hit), "mode {mode} {relation:?}");
            assert!(
                !words(!low, !high).hides(&hit),
                "mode {mode} {relation:?} OFF"
            );
            for (other_mode, other_relation, ..) in rows {
                if (other_mode, other_relation) != (mode, relation) {
                    let other = at(other_mode, other_relation);
                    assert!(!words(low, high).hides(&other), "{mode} hides {other_mode}");
                }
            }
        }
    }

    #[test]
    fn row_13_alone_hides_the_result_of_the_players_own_healing_spell() {
        let result = line(Some(31));
        assert!(policy(1 << 5).hides(&result));
        assert!(!policy(!(1 << 5)).hides(&result));
        assert!(
            !policy(1 << 4).hides(&result),
            "row 12 hides only the start line"
        );
    }

    #[test]
    fn each_npc_row_hides_only_npc_lines_of_its_mode() {
        use ActorRelation::{MonsterOnOther, Npc, OtherPc};
        // (mode, first word) of rows 44, 45, 42 and 43.
        let rows = [(40, 1 << 11), (41, 1 << 12), (110, 1 << 25), (112, 1 << 10)];
        for (mode, bit) in rows {
            assert!(words(bit, 0).hides(&related(mode, Npc)), "mode {mode}");
            assert!(
                !words(!bit, !0).hides(&related(mode, Npc)),
                "mode {mode} OFF"
            );
            for (other, _) in rows {
                if other != mode {
                    assert!(
                        !words(bit, 0).hides(&related(other, Npc)),
                        "{mode} hides {other}"
                    );
                }
            }
        }
        // Rows 36-39 and 41 ON leave the NPC lines of the shared modes visible.
        let others_rows = (1 << 28) | (1 << 29);
        assert!(!words(others_rows, 0b11).hides(&related(40, Npc)));
        assert!(!words(others_rows, 0b11).hides(&related(41, Npc)));
        // Rows 42-45 leave the others' lines of those modes visible.
        let npc_rows = (1 << 11) | (1 << 12) | (1 << 25) | (1 << 10);
        for relation in [OtherPc, MonsterOnOther] {
            assert!(!words(npc_rows, 0).hides(&related(40, relation)));
            assert!(!words(npc_rows, 0).hides(&related(41, relation)));
        }
        assert!(!words(npc_rows, 0).hides(&line(Some(110))), "own readies");
    }

    #[test]
    fn each_allies_row_hides_only_its_observed_modes() {
        // (row bit, modes the row hides) of rows 24-29.
        let rows: [(u32, &[u8]); 6] = [
            (24, &[168, 177]),
            (18, &[174]),
            (19, &[163]),
            (20, &[164]),
            (21, &[181, 186]),
            (22, &[185]),
        ];
        for (bit, modes) in rows {
            for &mode in modes {
                assert!(words(1 << bit, 0).hides(&line(Some(mode))), "mode {mode}");
                assert!(
                    !words(!(1 << bit), !0).hides(&line(Some(mode))),
                    "{mode} OFF"
                );
            }
            for (other, others) in rows {
                if other != bit {
                    for &mode in others {
                        assert!(
                            !words(1 << bit, 0).hides(&line(Some(mode))),
                            "{bit} hides {mode}"
                        );
                    }
                }
            }
        }
        let party_modes = [25, 26, 33, 32, 51, 105, 107, 109];
        let allies_on = (0b11111 << 18) | (1 << 24);
        for mode in party_modes {
            assert!(!words(allies_on, 0).hides(&line(Some(mode))), "{mode}");
        }
    }

    fn entity(id: u32, act_index: u16, kind: EntityKind, claim_id: u32) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id,
            act_index,
            kind,
            name: None,
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    fn member(id: u32, act_index: u16, party_no: u8) -> kuluu_snapshot::PartyMember {
        kuluu_snapshot::PartyMember {
            id,
            act_index,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no,
            is_level_sync: false,
            in_mog_house: false,
        }
    }

    fn result(source_id: u32, target_id: u32, message_id: u16) -> BattleResultMeta {
        BattleResultMeta {
            packet: kuluu_snapshot::BattlePacketKind::Action,
            message_id,
            source_id,
            target_id,
            slot: kuluu_snapshot::BattleResultSlot::Main,
        }
    }

    const ME: u32 = 7;
    const PARTY: u32 = 8;
    const ALLY: u32 = 9;
    const OTHER_PC: u32 = 10;
    const PET: u32 = 30;
    const CLAIMED_MOB: u32 = 0x0100_4001;
    const UNCLAIMED_MOB: u32 = 0x0100_4002;
    const NPC: u32 = 0x0100_4003;
    const PARTY_PET: u32 = 0x0100_4004;
    const ALLY_PET: u32 = 0x0100_4005;
    const CHARMED_MOB: u32 = 0x0100_4006;

    fn scene() -> SceneSnapshot {
        SceneSnapshot {
            self_char_id: Some(ME),
            entities: vec![
                entity(ME, 1, EntityKind::Pc, 0),
                entity(PARTY, 2, EntityKind::Pc, 0),
                entity(ALLY, 3, EntityKind::Pc, 0),
                entity(OTHER_PC, 4, EntityKind::Pc, 0),
                entity(PET, 30, EntityKind::Pet, 0),
                entity(CLAIMED_MOB, 20, EntityKind::Mob, ME),
                entity(UNCLAIMED_MOB, 21, EntityKind::Mob, 0),
                entity(NPC, 22, EntityKind::Npc, 0),
                entity(PARTY_PET, 31, EntityKind::Pet, 0),
                entity(ALLY_PET, 32, EntityKind::Pet, 0),
                entity(CHARMED_MOB, 23, EntityKind::Mob, 0),
            ],
            party: vec![member(ME, 1, 1), member(PARTY, 2, 1), member(ALLY, 3, 2)],
            entity_masters: [(30, 1), (31, 2), (32, 3), (23, 1)]
                .map(
                    |(act_index, master_act_index)| kuluu_snapshot::EntityMaster {
                        act_index,
                        master_act_index,
                    },
                )
                .to_vec(),
            self_pet_targid: Some(30),
            ..Default::default()
        }
    }

    #[test]
    fn relation_classes_follow_the_reference_order() {
        let snapshot = scene();
        let filter = BattleMessageFilter::from_snapshot(None, &snapshot);
        let class = |source, target| filter.relation_class(source, target);
        use BattleRelationClass::*;
        assert_eq!(class(UNCLAIMED_MOB, ME), TargetYouOrPet);
        assert_eq!(class(UNCLAIMED_MOB, PET), TargetYouOrPet);
        assert_eq!(class(ME, ME), TargetYouOrPet, "target is tested first");
        assert_eq!(class(ME, UNCLAIMED_MOB), SourceYouOrPet);
        assert_eq!(class(PET, UNCLAIMED_MOB), SourceYouOrPet);
        assert_eq!(class(PARTY, UNCLAIMED_MOB), PartySource);
        assert_eq!(class(UNCLAIMED_MOB, PARTY), PartyTarget);
        assert_eq!(class(PARTY, PARTY), PartySource, "source wins in a pair");
        assert_eq!(class(ALLY, UNCLAIMED_MOB), AllianceSource);
        assert_eq!(class(UNCLAIMED_MOB, ALLY), AllianceTarget);
        assert_eq!(class(CLAIMED_MOB, OTHER_PC), ClaimedMonsterSource);
        assert_eq!(class(OTHER_PC, CLAIMED_MOB), ClaimedMonsterTarget);
        assert_eq!(class(OTHER_PC, UNCLAIMED_MOB), OtherPcSource);
        assert_eq!(class(UNCLAIMED_MOB, OTHER_PC), OtherPcTarget);
        assert_eq!(class(UNCLAIMED_MOB, NPC), Fallback);
        assert_eq!(class(ME, PARTY), SourceYouOrPet, "you win over party");
        assert_eq!(class(CHARMED_MOB, UNCLAIMED_MOB), SourceYouOrPet);
        assert_eq!(class(PARTY_PET, UNCLAIMED_MOB), PartySource);
        assert_eq!(class(UNCLAIMED_MOB, PARTY_PET), PartyTarget);
        assert_eq!(class(ALLY_PET, UNCLAIMED_MOB), AllianceSource);
        assert_eq!(class(UNCLAIMED_MOB, ALLY_PET), AllianceTarget);
    }

    #[test]
    fn the_role_table_maps_each_class_to_its_reference_row_bit() {
        use BattleRelationClass::*;
        // Hit (message 1, role 9) and miss (message 15, role 10).
        let hit = [
            (SourceYouOrPet, 1 << 6),
            (TargetYouOrPet, 1 << 9),
            (PartySource, 1 << 14),
            (PartyTarget, 1 << 17),
            (AllianceSource, 1 << 19),
            (AllianceTarget, 1 << 22),
            (ClaimedMonsterSource, 0x4000_0010),
            (ClaimedMonsterTarget, 0x4000_0080),
            (OtherPcSource, 1 << 28),
            (OtherPcTarget, 0x4000_0002),
            (Fallback, 1 << 11),
        ];
        for (class, mask) in hit {
            assert_eq!(
                BattleMessageFilter::mask_for(class, 1),
                Some(mask),
                "{class:?}"
            );
        }
        let miss = [
            (SourceYouOrPet, 1 << 7),
            (TargetYouOrPet, 1 << 8),
            (PartySource, 1 << 15),
            (PartyTarget, 1 << 16),
            (AllianceSource, 1 << 20),
            (AllianceTarget, 1 << 21),
            (ClaimedMonsterSource, 0x4000_0020),
            (ClaimedMonsterTarget, 0x4000_0040),
            (OtherPcSource, 1 << 29),
            (OtherPcTarget, 0x4000_0001),
            (Fallback, 1 << 12),
        ];
        for (class, mask) in miss {
            assert_eq!(
                BattleMessageFilter::mask_for(class, 15),
                Some(mask),
                "{class:?}"
            );
        }
        assert_eq!(BattleMessageFilter::mask_for(Fallback, 1024), None);
    }

    #[test]
    fn the_words_hide_both_outputs_of_a_matching_result() {
        let snapshot = scene();
        let filter = |words| BattleMessageFilter::from_snapshot(Some(words), &snapshot);
        // Own attacks (B6) hide the player's own hit, not an incoming hit.
        let own = filter([1 << 6, 0]);
        assert!(own.hides(&result(ME, UNCLAIMED_MOB, 1)));
        assert!(!own.hides(&result(UNCLAIMED_MOB, ME, 1)));
        // Damage you take (B9) hides the hit on the player.
        let taken = filter([1 << 9, 0]);
        assert!(taken.hides(&result(UNCLAIMED_MOB, ME, 1)));
        assert!(!taken.hides(&result(ME, UNCLAIMED_MOB, 1)));
        // Attacks by foes (C4) hide a party-claimed monster's hit on an outsider.
        let foes = filter([0, 1 << 4]);
        assert!(foes.hides(&result(CLAIMED_MOB, OTHER_PC, 1)));
        assert!(!foes.hides(&result(UNCLAIMED_MOB, OTHER_PC, 1)));
        // Damage taken by others (C1) hides an unclaimed monster's hit on an outsider.
        let others = filter([0, 1 << 1]);
        assert!(others.hides(&result(UNCLAIMED_MOB, OTHER_PC, 1)));
        assert!(!others.hides(&result(CLAIMED_MOB, OTHER_PC, 1)));
        // No words hides nothing.
        assert!(
            !BattleMessageFilter::from_snapshot(None, &snapshot).hides(&result(
                ME,
                UNCLAIMED_MOB,
                1
            ))
        );
    }

    /// The Chat Filters row 36 (C3, "Special actions started on/by others")
    /// hid a monster's readies line on a character outside the party, and rows
    /// 30 to 35 did not (docs/survey-4ce9-w2-chat-filters-20261203.json).
    #[test]
    fn the_others_started_row_hides_a_monster_readies_line_on_an_outsider() {
        const READIES: u16 = 43;
        let snapshot = scene();
        let filter = |low, high| BattleMessageFilter::from_snapshot(Some([low, high]), &snapshot);
        let readies = result(UNCLAIMED_MOB, OTHER_PC, READIES);
        assert!(filter(0, 1 << 3).hides(&readies));
        assert!(!filter(0, 0).hides(&readies));
        let foe_rows = 0b11_1111 << 4;
        assert!(!filter(0, foe_rows).hides(&readies));
    }

    #[test]
    fn a_line_with_result_metadata_uses_the_exact_table() {
        let snapshot = scene();
        let policy = ChatFilterPolicy {
            words: Some([1 << 6, 0]),
        };
        let filter = BattleMessageFilter::from_snapshot(policy.words, &snapshot);
        let mut line = line(Some(20));
        line.battle = Some(result(ME, UNCLAIMED_MOB, 1));
        assert!(policy.hides_with_filter(&line, &filter));
        line.battle = Some(result(UNCLAIMED_MOB, ME, 1));
        assert!(!policy.hides_with_filter(&line, &filter));
    }

    #[test]
    fn the_snapshot_words_win_over_a_stale_policy_publication() {
        let mut snapshot = scene();
        snapshot.chat_filter_words = Some([1 << 6, 0]);
        let policy = ChatFilterPolicy {
            words: Some([0, 0]),
        };
        assert_eq!(policy.effective_words(&snapshot), Some([1 << 6, 0]));
        let filter = policy.filter(&snapshot);
        assert!(filter.hides(&result(ME, UNCLAIMED_MOB, 1)));
        snapshot.chat_filter_words = None;
        assert_eq!(policy.effective_words(&snapshot), Some([0, 0]));
    }

    #[test]
    fn clearing_the_snapshot_pet_facts_clears_the_pet_relation() {
        let mut snapshot = scene();
        let before = BattleMessageFilter::from_snapshot(None, &snapshot);
        assert_eq!(
            before.relation_class(UNCLAIMED_MOB, PET),
            BattleRelationClass::TargetYouOrPet
        );
        snapshot.self_pet_targid = None;
        snapshot.entity_masters.clear();
        let after = BattleMessageFilter::from_snapshot(None, &snapshot);
        assert_eq!(
            after.relation_class(UNCLAIMED_MOB, PET),
            BattleRelationClass::Fallback
        );
    }
}
