//! The reference chat-log mode of a battle line.
//!
//! The battle message table carries no log mode. The reference derives one
//! from who acts on whom, and Config > Font Colors and Log use it to colour
//! and route the line (docs/config-page-observations.md, "Message
//! classes"). Observed: damage to the player is mode 28 and a miss on the
//! player 29; the player's own hit on another is 20 and the player's own
//! miss 21; the player's HP recovery is 31. A status gain is 101 on the
//! player and 111 on anyone else; a status end or wear-off is 191 for
//! everyone (docs/status-message-observations.json). The player's own
//! training-regime rewards, "<player> obtains N gil." and "<player> obtains N
//! tabs.", are 131. Another party member's lines were observed from a party
//! observer: a member's hit or spell damage on a monster is 25, a monster's hit or spell damage on
//! a member is 32, and a member's defeat line is 37. A paired lock-server trial adds a member's
//! miss on a monster as 26 and a monster's miss on a member as 33. In the same trial a monster's
//! area skill takes the hit modes: the skill line with the player's damage is 28 and a member's
//! secondary damage line is 32. A hit, with its critical hit form, by or on a character outside the
//! party is mode 40 and a miss is mode 41 (docs/chat-filters-paired-observations-20261202.json,
//! observer cases; docs/damage-display-pc-vs-pc-paired-survey-131d-w224-20261206.json). The Chat
//! Filters rows of those modes split on [`ActorRelation`], which follows the kind of the acting
//! entity.
//!
//! The remaining messages take [`MODE_TABLE`], the reference modes of
//! messages between player characters outside a party
//! (docs/font-colors-reference-mode-table-implement-1462-w12-20261222.json).
//! A third party's line from a monster, pet or NPC keeps the NPC rules below,
//! and a party member's lines take [`PARTY_TABLE`] before these.
//!
//! A paired RDM trial (docs/combat-rdm4-spell-ws-aggro-paired-e684-w30-20261215.json)
//! refines the player's own lines. Starts casting on a monster is mode 50;
//! the beneficial casts on the player stay 52. "<player> readies <weapon skill>." is
//! 110. "Unable to see <target>." on a swing and "You cannot see <target>."
//! on a weapon skill are 122. "casts <spell>." or "uses <weapon skill>." with
//! the damage line under it is one log entry in mode 20, as own hits are.

use crate::state::{ActorRelation, ChatChannel, ChatLine, EntityKind};

/// The ids of the party and alliance the player sits in, as the server's
/// party table and member attributes name them. It tells a party member from
/// an alliance member and from an outsider when a battle line is classified.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct PartyRoster {
    /// Each member's party number in the alliance, when the group list gave one.
    members: std::collections::HashMap<u32, Option<u8>>,
    /// The player's own party number, once the player's group list entry arrived.
    own_party: Option<u8>,
}

impl PartyRoster {
    /// Replaces the roster with the `(unique_no, party_no)` pairs of a new
    /// party table. The entry for `self_id` sets the player's own party.
    pub(crate) fn replace(&mut self, members: impl IntoIterator<Item = (u32, u8)>, self_id: u32) {
        self.clear();
        for (id, party_no) in members {
            self.set_party(id, party_no, id == self_id);
        }
    }

    /// Adds a member whose party number is not known.
    pub(crate) fn insert(&mut self, id: u32) {
        self.members.entry(id).or_insert(None);
    }

    /// Records a member's party number from a group list entry. `is_self`
    /// marks the player's own entry, which sets the party the others compare to.
    pub(crate) fn set_party(&mut self, id: u32, party_no: u8, is_self: bool) {
        let known = (party_no != ffxi_proto::decode::NO_PARTY).then_some(party_no);
        self.members.insert(id, known);
        if is_self {
            self.own_party = known;
        }
    }

    /// Forgets the party on a zone change or a new session.
    pub(crate) fn clear(&mut self) {
        self.members.clear();
        self.own_party = None;
    }

    /// True for a member of the player's own party. A member whose party
    /// number is unknown counts as party.
    fn contains(&self, id: u32) -> bool {
        id != 0
            && self
                .members
                .get(&id)
                .is_some_and(|no| no.is_none() || self.own_party.is_none() || *no == self.own_party)
    }

    /// True for a member of another party of the player's alliance.
    fn is_ally(&self, id: u32) -> bool {
        id != 0 && self.members.contains_key(&id) && !self.contains(id)
    }
}

/// "<caster> hits <target> for N points of damage."
const MSG_HIT: u16 = 1;
/// "<caster> misses <target>."
const MSG_MISS: u16 = 15;
/// "<caster> casts <spell>. <target> takes N points of damage."
const MSG_SPELL_DAMAGE: u16 = 2;
/// "<caster> uses <skill>. <target> takes N points of damage.", the first
/// target of a monster skill.
const MSG_SKILL_DAMAGE: u16 = 185;
/// "<target> takes N points of damage.", each further target of an area skill.
const MSG_SKILL_DAMAGE_SECONDARY: u16 = 264;
/// "<caster> defeats <target>."
const MSG_DEFEATS: u16 = 6;
/// "<player> was defeated by the <monster>."
pub(super) const MSG_PLAYER_DEFEATED_BY: u16 = 97;
/// "<player> falls to the ground." A GM `!hp 0` prints it for the fallen player.
pub(super) const MSG_FALLS_TO_GROUND: u16 = 20;
/// "<target> recovers N HP."
const MSG_RECOVER_HP: u16 = 24;
/// "<caster> casts <spell>. <target> recovers N HP."
const MSG_MAGIC_RECOVERS_HP: u16 = 7;
/// "<caster> scores a critical hit!" and the damage line under it.
const MSG_CRITICAL_HIT: u16 = 67;
/// "<player> gains N experience points."
const MSG_EXP_GAINED: u16 = 8;
/// "EXP chain #n!" and the experience line, two rows of one entry.
pub(super) const MSG_EXP_CHAIN: u16 = 253;
/// "<player> attains level N!"
const MSG_LEVEL_UP: u16 = 9;
/// "<player> falls to level N.", which the reference logged as mode 133 for the
/// player and for another character
/// (docs/interaction-pairs-paired-observations-survey-131d-w394-20261208.json).
const MSG_LEVEL_DOWN: u16 = 11;
const LEVEL_DOWN_MODE: u8 = 133;
const MSG_TIME_LEFT: u16 = 202;
/// "<target> is no longer <status>."
const MSG_STATUS_NO_LONGER: u16 = 204;
/// "<target>'s <status> effect wears off."
pub(super) const MSG_STATUS_WEARS_OFF: u16 = 206;
/// "<target> gains the effect of <status>.", as the server sends it for an
/// effect applied outside an action. Ids 205 and 266 share the wording but
/// their modes were not observed.
const MSG_STATUS_GAIN: u16 = 280;
/// "<target> obtains N gil." after a training regime.
const MSG_OBTAINS_GIL: u16 = 565;
/// "<target> obtains N tabs. (Total: M)" after a training regime.
const MSG_OBTAINS_TABS: u16 = 566;
/// "<caster> casts <spell> on <target>." with no result text, as Raise prints
/// it. The reference logged it as mode 122 for the caster and for the target.
const MSG_CASTS_ON: u16 = 309;
const CASTS_ON_MODE: u8 = 122;
/// "<caster> starts casting <spell> on <target>."
const MSG_STARTS_CASTING: u16 = 327;
/// "<entity> readies <skill>.", the start of a weapon skill.
pub(super) const MSG_READIES: u16 = 43;
/// "Unable to see <target>.", an auto-attack swing refused out of sight.
const MSG_UNABLE_TO_SEE: u16 = 5;
/// "You cannot see <target>.", a weapon skill refused out of sight.
const MSG_CANNOT_SEE: u16 = 217;
/// "<caster> uses <skill>, but misses <target>."
const MSG_SKILL_MISS: u16 = 188;
/// "<target> parries <caster>'s attack with <weapon>."
const MSG_PARRIES: u16 = 70;
/// "Additional effect: <target> takes N additional points of damage.", which
/// takes the mode of the hit it follows.
const MSG_ADDITIONAL_DAMAGE: u16 = 229;
/// "Additional effect: N MP drained from <target>."
const MSG_ADDITIONAL_MP_DRAIN: u16 = 162;
/// "<caster> casts <spell>. <target> resists the spell."
const MSG_RESIST: u16 = 85;
/// "<target> recovers N MP."
const MSG_RECOVER_MP: u16 = 25;
/// "<caster> casts <spell>. <target> gains the effect of <status>.", both wordings.
const MSG_CAST_GAINS: [u16; 2] = [230, 266];
/// "<target> is <status>." and "<target> receives the effect of <status>." under a spell.
const MSG_CAST_AFFLICTS: [u16; 2] = [236, 237];
/// "<caster> uses <skill>. <target> is <status>." and its sibling wordings.
const MSG_STATUS_EFFECT: [u16; 4] = [127, 231, 242, 277];
/// "<target> is <status>." after a skill: the wordings with an observed mode.
const MSG_SKILL_AFFLICTS: [u16; 3] = [127, 242, 277];
/// "<caster> uses <skill>. <target> gains the effect of <status>.", observed
/// for a monster that strengthens itself.
const MSG_SKILL_GAINS_EFFECT: u16 = 186;
/// "<user> uses <ability> on <target>.", observed for Provoke.
const MSG_USES_ABILITY_ON: u16 = 119;
/// Plain "<player> uses <ability>." lines: UsesJobAbility (100),
/// UsesJobAbility2 (101) and the generic ability line (116). The player's own
/// Afflatus Solace, Convert and pet command lines are mode 101, white
/// (docs/abilities-menu-level99-observations.json,
/// docs/combat-world-nov-retrial-survey-131d-w429-20261208.json,
/// docs/action-shorthand-observations.json).
const MSG_USES_ABILITY: [u16; 3] = [100, 101, 116];
/// "<caster> uses <skill>. No effect on <target>."
const MSG_NO_EFFECT: u16 = 189;
/// "No effect on <target>.", as a GM `!addeffect` of a held effect prints it.
/// The reference logs it as mode 59 on the player and 69 on another
/// (docs/config-client-local-paired-observations-20261201.json).
const MSG_TARGET_NO_EFFECT: u16 = 283;
/// "<target>'s <skill> skill rises 0.N points."
const MSG_SKILL_RISES: u16 = 38;
/// "<target>'s <skill> skill reaches level N."
const MSG_SKILL_REACHES_LEVEL: u16 = 53;
/// Merit Points Raise and Lower results ("Your Max HP modification has risen
/// to level 1.") and the log modes the reference stored them under.
const MSG_MERIT_RAISED: u16 = 380;
const MSG_MERIT_LOWERED: u16 = 381;
const MERIT_RAISED_MODE: u8 = 132;
const MERIT_LOWERED_MODE: u8 = 123;
/// The job point result line shares the merit raise mode
/// (docs/job-points-observations-20261223.md).
const MSG_JOB_POINT_CATEGORY_RAISED: u16 = 720;
/// "You have undertaken <objective>." for a Records of Eminence set
/// (vendor/server/src/map/enums/msg_basic.h ROEStart, server contract).
pub(super) const MSG_ROE_START: u16 = 704;
/// "<player> gains N limit points." at level 99, and the level cap and support
/// job restriction lines. The Bead kuluu-next-vxne.63 records the reference
/// modes from the ynvc re-trial: 131 for limit points, 123 for restrictions.
const MSG_LIMIT_POINTS: u16 = 371;
const MSG_LEVEL_RESTRICTION: [u16; 3] = [314, 107, 477];
/// "<player> learns <spell>!", a Blue Magic spell learned from a defeated monster. The
/// reference logged the player's own line as mode 129
/// (docs/blue-magic-learning-paired-observations-implement-0e8f-w46-20261224.json).
/// Another character's line was not observed.
const MSG_LEARNS_SPELL: u16 = 419;
const OWN_LEARNS_SPELL_MODE: u8 = 129;
/// "<target> is too far away." from the server, reference mode 122.
const MSG_TOO_FAR_AWAY: u16 = 78;
/// "You cannot call for help at this time.", the refusal to `/help`
/// (docs/help-call-for-help-observations-20261214.md, reference mode 122).
const MSG_CANNOT_CALL_FOR_HELP: u16 = 22;
/// "The <player> is paralyzed." when paralysis stops an action. The reference
/// logs it on mode 122 (paired !synnpcfight trial, kuluu-next-1yjl.90).
const MSG_IS_PARALYZED: u16 = 29;
/// "<target> is paralyzed." the same refusal named for a monster; mode 122 too.
const MSG_TARGET_IS_PARALYZED: u16 = 84;
/// "<player> calls for help!" after `/help` on a claimed mob. The reference
/// logs it on mode 16 (docs/help-call-for-help-observations-20261214.md).
const MSG_CALLS_FOR_HELP: u16 = 19;
const CALLS_FOR_HELP_MODE: u8 = 16;
/// "Level Sync will be deactivated in 30 seconds." and the leader line under
/// it, one battle packet with two rows. The reference logs both rows as mode
/// 122 (paired Level Sync trial, kuluu-next-0x8c.19).
const MSG_LEVEL_SYNC_DEACTIVATION: u16 = 553;
/// "Unable to use item." from the server for a refused `/item`; the reference
/// logged it as mode 122 (kuluu-next-1yjl.88, implement-3471-w113 trial).
const MSG_ITEM_UNABLE_TO_USE: [u16; 2] = [55, 56];
/// "Unable to use the <item>. <target>'s inventory is full." for a toolbag
/// used with a full bag; the reference logged it as mode 123.
const MSG_ITEM_NO_USE_INVENTORY: u16 = 308;
const LIMIT_POINTS_MODE: u8 = 131;
const RESTRICTION_MODE: u8 = 123;
const TOO_FAR_AWAY_MODE: u8 = 122;
/// The reference logged the Records of Eminence set line as mode 121
/// (docs/roe-observations.json).
const ROE_START_MODE: u8 = 121;
/// The Records of Eminence completion, reward, record and progress lines
/// (messageBasic 690 to 699, 706, 707, 709 and 710). The paired First Step
/// Forward trial logged them as mode 127 (kuluu-next-0x8c.5).
const ROE_LINE_MODE: u8 = 127;
const MSG_ROE_TIMED: u16 = 705;
/// "<player> gains N moogle segments." (messageBasic 824). The reference logs it on mode 127
/// (docs/lock-bundle-mixed2-paired-observations-20261203-w52.json).
const MSG_MOG_SEGMENTS: u16 = 824;
const MSG_ROE_LINES: [u16; 14] = [
    690, 691, 692, 693, 694, 695, 696, 697, 698, 699, 706, 707, 709, 710,
];

// UniqueNoCas and UniqueNoTar of 0x029 and 0x02D
// (vendor/server/src/map/packets/s2c/0x029_battle_message.h GP_SERV_COMMAND_BATTLE_MESSAGE).
const BATTLE_MESSAGE_CASTER_OFFSET: usize = 0;
const BATTLE_MESSAGE_TARGET_OFFSET: usize = 4;

/// Messages that report a kill's reward after its "defeats" line.
const KILL_REWARD_MESSAGES: [u16; 4] = [
    MSG_EXP_GAINED,
    MSG_EXP_CHAIN,
    MSG_LIMIT_POINTS,
    MSG_OBTAINS_GIL,
];
/// Targets [`DefeatTags`] remembers before it forgets them all. A target that dies is
/// forgotten at once, so only targets hit and never killed fill it.
const REMEMBERED_TARGETS: usize = 512;

/// Tags the lines that report a kill with the 0x028 result that killed, so the viewer
/// prints them after the killing hit (docs/combat-war1-hare-paired-lines-f3aa-w13-20261214.json:
/// hit, "defeats", then EXP). "was defeated by" stays untagged: the reference prints it before
/// the killing hit (docs/combat-defeat-line-order-paired-f3aa-w16-20261214.json).
#[derive(Debug, Default)]
pub(crate) struct DefeatTags {
    /// The last tagged 0x028 result on each target.
    last_result: std::collections::HashMap<u32, crate::state::BattleResultTag>,
    /// The killing result of the latest "defeats" message. Its reward lines take it.
    kill: Option<crate::state::BattleResultTag>,
}

impl DefeatTags {
    /// Remembers the results of one 0x028's lines by target.
    pub(crate) fn note_action(&mut self, lines: &[ChatLine]) {
        if self.last_result.len() >= REMEMBERED_TARGETS {
            self.last_result.clear();
        }
        for tag in lines.iter().filter_map(|line| line.result) {
            self.last_result.insert(tag.target_id, tag);
        }
    }

    /// Tags the lines of one battle message about `target`: a "defeats" line takes the last
    /// result on `target`, and a reward line takes the latest kill's.
    pub(crate) fn tag_message(&mut self, lines: &mut [ChatLine], message_num: u16, target: u32) {
        let tag = if message_num == MSG_DEFEATS {
            self.kill = self.last_result.remove(&target);
            self.kill
        } else if KILL_REWARD_MESSAGES.contains(&message_num) {
            self.kill
        } else {
            None
        };
        for line in lines.iter_mut().filter(|line| line.result.is_none()) {
            line.result = tag;
        }
    }
}

/// The order in which one datagram's sub-packets reach the log: arrival order, with defeat
/// messages ahead of the killing action, and zone-text (0x02A family) and 0x02D battle
/// messages after the chat lines. A later packet that [`super::zone_lines_print_before`]
/// names ends the wait, so the held lines print before it.
///
/// A GM `!addkeyitem` answers 0x02A "Obtained key item" then 0x017 chat, and the reference
/// logs the GM text first. `!givexp` answers 0x02D before the 0x017 reply, and the
/// reference's message manager queues it until its next update (FFXiMain.dll 30261102_0
/// handler 0x1009EB10; kuluu-next-0x8c.3). A treasure chest answers 0x02A "You unlock the
/// chest!" then 0x053 "obtains N gil.", and the reference logs them in that order
/// (kuluu-next-7b3c).
///
/// A refused Take of a held Rare item answers 0x009 "You cannot possess more
/// than one of that item." ahead of the 0x04B result, and the reference logs
/// the delivery window's refusal first.
pub(super) fn log_order<'a>(
    subs: Vec<ffxi_proto::framing::SubPacket<'a>>,
) -> Vec<ffxi_proto::framing::SubPacket<'a>> {
    let mut ordered = Vec::with_capacity(subs.len());
    let mut held = Vec::new();
    let refused_rare_take = subs.iter().any(is_refused_rare_take);
    for sub in defeat_messages_first(subs) {
        if waits_for_log_tail(&sub) || refused_rare_take && is_held_rare_message(&sub) {
            held.push(sub);
            continue;
        }
        if super::zone_lines_print_before(sub.opcode) {
            ordered.append(&mut held);
        }
        ordered.push(sub);
    }
    ordered.append(&mut held);
    ordered
}

/// `MsgStd::ItemEx` (vendor/server/src/map/enums/msg_std.h).
const MSG_STD_ITEM_EX: u16 = 220;

fn is_held_rare_message(sub: &ffxi_proto::framing::SubPacket<'_>) -> bool {
    sub.opcode == ffxi_proto::map::s2c::MESSAGE
        && super::battle_text::std_message_number(sub.data) == Some(MSG_STD_ITEM_EX)
}

fn is_refused_rare_take(sub: &ffxi_proto::framing::SubPacket<'_>) -> bool {
    use ffxi_proto::map::pbx;
    sub.opcode == ffxi_proto::map::s2c::PBX_RESULT
        && ffxi_proto::decode::PbxResult::decode(sub.data).is_ok_and(|r| {
            r.command == pbx::command::GET
                && r.result == pbx::result::TAKE_FAILED
                && crate::state::DeliveryBoxNo::from_wire(r.box_no)
                    == Some(crate::state::DeliveryBoxNo::Incoming)
        })
}

/// A defeat message keeps its place, because [`defeat_messages_first`] has moved it.
fn waits_for_log_tail(sub: &ffxi_proto::framing::SubPacket<'_>) -> bool {
    super::ZONE_MESSAGE_OPCODES.contains(&sub.opcode)
        || sub.opcode == ffxi_proto::map::s2c::BATTLE_MESSAGE2 && !is_player_defeat(sub)
}

fn is_player_defeat(sub: &ffxi_proto::framing::SubPacket<'_>) -> bool {
    use ffxi_proto::map::s2c;
    matches!(sub.opcode, s2c::BATTLE_MESSAGE | s2c::BATTLE_MESSAGE2)
        && sub
            .data
            .get(20..22)
            .is_some_and(|m| u16::from_le_bytes([m[0], m[1]]) == MSG_PLAYER_DEFEATED_BY)
}

/// Moves each "was defeated by" message of one datagram ahead of the nearest
/// earlier action packet of the killer, or on the defeated character, so its
/// log line precedes the killing hit's line. The message's actor is the
/// killer and its target is the defeated character, as `subject_is_tar` reads it.
///
/// Paired trial 2026-12-14 (docs/combat-defeat-line-order-paired-f3aa-w16-20261214.json):
/// the reference logs "<player> was defeated by the <monster>." before the
/// hit line that killed the player, for the player and for another character.
/// Other action packets and messages of the datagram keep arrival order.
fn defeat_messages_first<'a>(
    mut subs: Vec<ffxi_proto::framing::SubPacket<'a>>,
) -> Vec<ffxi_proto::framing::SubPacket<'a>> {
    use ffxi_proto::map::s2c;
    let message_id = |data: &[u8], at: usize| {
        data.get(at..at + 4)
            .map(|id| u32::from_le_bytes([id[0], id[1], id[2], id[3]]))
    };
    for index in 0..subs.len() {
        if !is_player_defeat(&subs[index]) {
            continue;
        }
        let killer = message_id(subs[index].data, BATTLE_MESSAGE_CASTER_OFFSET);
        let defeated = message_id(subs[index].data, BATTLE_MESSAGE_TARGET_OFFSET);
        let killing_action = |sub: &ffxi_proto::framing::SubPacket<'_>| {
            sub.opcode == s2c::BATTLE2
                && super::battle_text::battle2_actor_and_targets(sub.data).is_some_and(
                    |(actor, targets)| {
                        Some(actor) == killer
                            || defeated.is_some_and(|defeated| targets.contains(&defeated))
                    },
                )
        };
        if let Some(action) = subs[..index].iter().rposition(killing_action) {
            let defeat = subs.remove(index);
            subs.insert(action, defeat);
        }
    }
    subs
}

/// The reference logged the player's chain entry as mode 121 and the player's
/// parry as mode 29 (docs/combat-world-nov-retrial-survey-131d-w444-20261208.json).
const EXP_CHAIN_MODE: u8 = 121;
const PARRY_ON_SELF_MODE: u8 = 29;
/// The mode of `/check` and `/checkparam` result lines, observed in the
/// reference log whoever the target is.
const CHECK_LOG_MODE: u8 = 191;

/// Hit lines between third parties outside the party.
const THIRD_PARTY_HIT_MODE: u8 = 40;
/// Miss lines between third parties outside the party.
const THIRD_PARTY_MISS_MODE: u8 = 41;
/// A starts-casting line of an outside character, or the player's own on themself.
const STARTS_CASTING_MODE: u8 = 52;
/// An ability-use line of the player or a character outside the party.
const ABILITY_USE_MODE: u8 = 65;
/// The player's own weapon-skill readies line.
const OWN_READIES_MODE: u8 = 110;
/// The player's own action refused because the target is out of sight.
const OUT_OF_SIGHT_MODE: u8 = 122;
/// The weapon-skill readies line of an NPC-class actor, and the effect line
/// of an NPC-class skill (docs/config-chat-filters-npc-rows-paired-observations-survey-67d9-p74-20261205.json).
/// A monster's readies and effect lines on another player use the same modes
/// (docs/survey-4ce9-w2-chat-filters-20261203.json).
const NPC_STATUS_EFFECT_MODE: u8 = 112;
/// A monster skill's miss line on an outsider, and the MP drain effect of a
/// party member's and an outsider's hit
/// (docs/additional-effect-chat-modes-implement-b978-w21-20261222.json).
const SKILL_MISS_ON_OTHER_MODE: u8 = 114;
const PARTY_MP_DRAIN_MODE: u8 = 34;
const OTHER_MP_DRAIN_MODE: u8 = 42;
/// A skill's status line on the player.
const STATUS_ON_SELF_MODE: u8 = 102;
/// A status gain on anyone but the player.
const OTHER_STATUS_GAIN_MODE: u8 = 111;
/// The "No effect on <target>." and resist lines between third parties outside the party;
/// [`MODE_TABLE`] holds the player's (59) and anyone else's (69)
/// (docs/lock-bundle-obdg2-paired-observations-20261204-survey-0a90-w10.json,
/// docs/party-music-chat-filters-paired-observations-20261204-survey-0a90-w17.json,
/// docs/survey-4ce9-w2-chat-filters-20261203.json).
const OTHER_RESIST_MODE: u8 = 69;
/// Alliance member lines, observed from a party observer
/// (docs/config-chat-filters-alliance-row43-paired-observations-survey-67d9-p75-20261205.json):
/// the member's hits and casts, miss, starts-casting, the monster's readies,
/// effect, skill miss, damage and miss against the member.
const ALLY_HIT_MODE: u8 = 163;
const ALLY_MISS_MODE: u8 = 164;
const ALLY_STARTS_CASTING_MODE: u8 = 168;
const ALLY_EFFECT_MODE: u8 = 174;
const ALLY_READIES_MODE: u8 = 177;
const ALLY_SKILL_MISS_MODE: u8 = 181;
const ALLY_DAMAGE_TAKEN_MODE: u8 = 185;
const ALLY_EVADE_MODE: u8 = 186;
/// The player's own hits, and own spell and weapon-skill damage, on another.
const OWN_HIT_MODE: u8 = 20;
/// The player's own recovery of another.
const OWN_RECOVER_OTHER_MODE: u8 = 23;
/// The lines of a party member who acts, and of anyone else acting on a party member,
/// as the player outside both sides sees them. The player's own lines and lines on the
/// player take [`MODE_TABLE`] (docs/party-battle-modes-implement-1462-w22-20261222.json;
/// additional damage: docs/additional-effect-chat-modes-implement-b978-w21-20261222.json).
struct PartyRow {
    messages: &'static [u16],
    member_acts: u8,
    on_member: u8,
}

const fn party_row(messages: &'static [u16], member_acts: u8, on_member: u8) -> PartyRow {
    PartyRow {
        messages,
        member_acts,
        on_member,
    }
}

const PARTY_TABLE: &[PartyRow] = &[
    party_row(&[MSG_HIT, MSG_CRITICAL_HIT, MSG_ADDITIONAL_DAMAGE], 25, 32),
    party_row(&[MSG_MISS], 26, 33),
    party_row(
        &[
            MSG_SPELL_DAMAGE,
            MSG_SKILL_DAMAGE,
            MSG_SKILL_DAMAGE_SECONDARY,
        ],
        25,
        32,
    ),
    party_row(
        &[MSG_MAGIC_RECOVERS_HP, MSG_RECOVER_HP, MSG_RECOVER_MP],
        24,
        35,
    ),
    party_row(&[MSG_SKILL_MISS], 114, 109),
    party_row(&MSG_USES_ABILITY, 106, 106),
    party_row(&[MSG_USES_ABILITY_ON], 65, 61),
    party_row(&[MSG_RESIST, MSG_NO_EFFECT, MSG_TARGET_NO_EFFECT], 68, 63),
    party_row(&MSG_CAST_GAINS, 64, 60),
    party_row(&MSG_CAST_AFFLICTS, 65, 61),
    party_row(&MSG_SKILL_AFFLICTS, 112, 107),
    party_row(&[MSG_STATUS_GAIN], OTHER_STATUS_GAIN_MODE, 106),
    party_row(&[MSG_STARTS_CASTING], 51, 52),
    party_row(&[MSG_READIES], 110, 105),
];

/// Another player's recovery line, observed on the reference for a character
/// outside the party that casts Cure on itself (kuluu-next-vxne.14).
const OTHER_RECOVER_MODE: u8 = 43;

/// What the session knows of the kinds of a line's caster and target.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct ActorKinds {
    pub(super) caster: Option<EntityKind>,
    pub(super) target: Option<EntityKind>,
}

impl From<Option<EntityKind>> for ActorKinds {
    /// The caster's kind alone, for a line whose mode does not follow the
    /// target's kind.
    fn from(caster: Option<EntityKind>) -> Self {
        Self {
            caster,
            target: None,
        }
    }
}

/// The relation of a third-party hit or miss line from the kinds of its
/// two sides. A character acting is [`ActorRelation::OtherPc`]. A character
/// outside the party that a monster acts on is [`ActorRelation::MonsterOnOther`].
/// When neither side is a character, the line is an NPC line. The session
/// cannot tell the player's pet or a party member's pet from another pet, so
/// pets count as NPCs. Entities of unknown kind have no relation.
fn third_party_relation(kinds: ActorKinds) -> Option<ActorRelation> {
    let non_pc = |kind| {
        matches!(
            kind,
            EntityKind::Mob | EntityKind::Npc | EntityKind::Pet | EntityKind::Other
        )
    };
    match (kinds.caster?, kinds.target) {
        (EntityKind::Pc, _) => Some(ActorRelation::OtherPc),
        (caster, Some(target)) if non_pc(caster) && non_pc(target) => Some(ActorRelation::Npc),
        (EntityKind::Mob, _) => Some(ActorRelation::MonsterOnOther),
        _ => None,
    }
}

/// The mode of a line that has an alliance member on one side, after the
/// player and the party were ruled out.
fn ally_mode(message_num: u16, caster_ally: bool) -> Option<u8> {
    let damage = matches!(
        message_num,
        MSG_HIT
            | MSG_CRITICAL_HIT
            | MSG_SPELL_DAMAGE
            | MSG_SKILL_DAMAGE
            | MSG_SKILL_DAMAGE_SECONDARY
    );
    Some(match (message_num, caster_ally) {
        (_, true) if damage => ALLY_HIT_MODE,
        (MSG_MISS, true) => ALLY_MISS_MODE,
        (MSG_STARTS_CASTING, true) => ALLY_STARTS_CASTING_MODE,
        (_, false) if damage => ALLY_DAMAGE_TAKEN_MODE,
        (MSG_MISS, false) => ALLY_EVADE_MODE,
        (MSG_SKILL_MISS, false) => ALLY_SKILL_MISS_MODE,
        (MSG_READIES, false) => ALLY_READIES_MODE,
        (n, false) if MSG_STATUS_EFFECT.contains(&n) => ALLY_EFFECT_MODE,
        _ => return None,
    })
}

/// Who may act on others' lines for [`ModeRow::others`] to apply. The player as
/// actor or target is not gated, except by [`ModeGate::OutsiderCaster`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModeGate {
    /// Any caster and target.
    Anyone,
    /// Both sides give a third-party relation.
    KnownKinds,
    /// A character or a non-character acts. Of a monster's lines on a character, only
    /// [`MSG_SKILL_DAMAGE`] was observed (docs/config-chat-filters-paired-observations-w78-20261203.json).
    PcOrNpc,
    /// A character outside the party and alliance acts on one outside them.
    OutsiderPc,
    /// The line is observed only with the player or an outside character
    /// acting, on any target.
    OutsiderCaster,
}

/// One message group of the reference mode table: the mode when the player is
/// affected, when others are, and when the player acts on another.
struct ModeRow {
    messages: &'static [u16],
    on_you: u8,
    others: u8,
    by_you: Option<u8>,
    gate: ModeGate,
}

const fn row(
    messages: &'static [u16],
    [on_you, others, by_you]: [u8; 3],
    gate: ModeGate,
) -> ModeRow {
    ModeRow {
        messages,
        on_you,
        others,
        by_you: Some(by_you),
        gate,
    }
}

const MODE_TABLE: &[ModeRow] = &[
    row(
        &[MSG_HIT, MSG_CRITICAL_HIT, MSG_ADDITIONAL_DAMAGE],
        [28, 40, 20],
        ModeGate::KnownKinds,
    ),
    row(&[MSG_MISS], [29, 41, 21], ModeGate::KnownKinds),
    row(
        &[MSG_SPELL_DAMAGE, MSG_SKILL_DAMAGE],
        [28, 40, 20],
        ModeGate::PcOrNpc,
    ),
    ModeRow {
        messages: &[MSG_SKILL_DAMAGE_SECONDARY],
        on_you: 28,
        others: 40,
        by_you: None,
        gate: ModeGate::PcOrNpc,
    },
    row(
        &[MSG_MAGIC_RECOVERS_HP, MSG_RECOVER_HP, MSG_RECOVER_MP],
        [31, 43, 23],
        ModeGate::Anyone,
    ),
    row(
        &[MSG_SKILL_MISS],
        [104, SKILL_MISS_ON_OTHER_MODE, SKILL_MISS_ON_OTHER_MODE],
        ModeGate::OutsiderPc,
    ),
    row(&MSG_USES_ABILITY, [101, 111, 101], ModeGate::OutsiderPc),
    row(
        &[MSG_USES_ABILITY_ON],
        [57, 65, 65],
        ModeGate::OutsiderCaster,
    ),
    row(&[MSG_RESIST], [59, 69, 67], ModeGate::OutsiderPc),
    row(
        &[MSG_NO_EFFECT, MSG_TARGET_NO_EFFECT],
        [59, 69, 67],
        ModeGate::Anyone,
    ),
    row(&MSG_CAST_GAINS, [56, 64, 64], ModeGate::OutsiderPc),
    row(&MSG_CAST_AFFLICTS, [57, 65, 65], ModeGate::OutsiderPc),
    row(
        &MSG_SKILL_AFFLICTS,
        [STATUS_ON_SELF_MODE, 112, 112],
        ModeGate::OutsiderPc,
    ),
    row(
        &[MSG_STATUS_GAIN],
        [101, OTHER_STATUS_GAIN_MODE, OTHER_STATUS_GAIN_MODE],
        ModeGate::Anyone,
    ),
    row(
        &[MSG_STARTS_CASTING],
        [52, 52, 50],
        ModeGate::OutsiderCaster,
    ),
    row(&[MSG_READIES], [100, 110, 110], ModeGate::OutsiderPc),
];

/// The [`MODE_TABLE`] mode of a line, when its row applies to these sides.
fn table_mode(
    message_num: u16,
    caster: u32,
    target: u32,
    self_id: u32,
    party: &PartyRoster,
    kinds: ActorKinds,
) -> Option<u8> {
    let row = MODE_TABLE
        .iter()
        .find(|row| row.messages.contains(&message_num))?;
    let outside = |id| !party.contains(id) && !party.is_ally(id);
    let outsider_caster =
        caster == self_id || (outside(caster) && kinds.caster == Some(EntityKind::Pc));
    let member_on_you = target == self_id && party.contains(caster);
    if row.gate == ModeGate::OutsiderCaster && !outsider_caster && !member_on_you {
        return None;
    }
    if target == self_id {
        return Some(row.on_you);
    }
    if caster == self_id {
        return row.by_you;
    }
    let applies = match row.gate {
        ModeGate::Anyone | ModeGate::OutsiderCaster => true,
        ModeGate::KnownKinds => third_party_relation(kinds).is_some(),
        ModeGate::PcOrNpc => match third_party_relation(kinds) {
            Some(ActorRelation::Npc) => true,
            Some(ActorRelation::OtherPc) => outside(caster) && outside(target),
            Some(ActorRelation::MonsterOnOther) => {
                message_num == MSG_SKILL_DAMAGE && outside(target)
            }
            _ => false,
        },
        ModeGate::OutsiderPc => outsider_caster && outside(target),
    };
    applies.then_some(row.others)
}

/// The mode of a line for `message_num` between `caster` and `target`, as the
/// player `self_id` sees it. `kinds` is what the session knows of the caster
/// and target entities.
pub(super) fn battle_log_mode(
    message_num: u16,
    caster: u32,
    target: u32,
    self_id: u32,
    party: &PartyRoster,
    kinds: impl Into<ActorKinds>,
) -> Option<u8> {
    let kinds = kinds.into();
    if super::is_check_message(message_num) {
        return Some(CHECK_LOG_MODE);
    }
    if message_num == MSG_ROE_START || message_num == MSG_ROE_TIMED {
        return Some(ROE_START_MODE);
    }
    match message_num {
        MSG_MERIT_RAISED | MSG_JOB_POINT_CATEGORY_RAISED => return Some(MERIT_RAISED_MODE),
        MSG_MERIT_LOWERED => return Some(MERIT_LOWERED_MODE),
        _ => {}
    }
    // A paired `!givexp` trial shows the unpartied peer's
    // attains-level line in white, like the player's own line.
    if message_num == MSG_LEVEL_UP {
        return Some(121);
    }
    if MSG_ROE_LINES.contains(&message_num) || message_num == MSG_MOG_SEGMENTS {
        return Some(ROE_LINE_MODE);
    }
    match message_num {
        MSG_LIMIT_POINTS => return Some(LIMIT_POINTS_MODE),
        MSG_LEVEL_DOWN => return Some(LEVEL_DOWN_MODE),
        MSG_CALLS_FOR_HELP => return Some(CALLS_FOR_HELP_MODE),
        MSG_TOO_FAR_AWAY
        | MSG_CANNOT_CALL_FOR_HELP
        | MSG_IS_PARALYZED
        | MSG_TARGET_IS_PARALYZED
        | MSG_LEVEL_SYNC_DEACTIVATION => return Some(TOO_FAR_AWAY_MODE),
        n if MSG_LEVEL_RESTRICTION.contains(&n) => return Some(RESTRICTION_MODE),
        MSG_ITEM_NO_USE_INVENTORY => return Some(RESTRICTION_MODE),
        n if MSG_ITEM_UNABLE_TO_USE.contains(&n) => return Some(TOO_FAR_AWAY_MODE),
        _ => {}
    }
    if self_id == 0 {
        return None;
    }
    let on_self = target == self_id;
    if message_num == MSG_CASTS_ON && (on_self || caster == self_id) {
        return Some(CASTS_ON_MODE);
    }
    if caster == self_id {
        match message_num {
            MSG_READIES => return Some(OWN_READIES_MODE),
            MSG_UNABLE_TO_SEE | MSG_CANNOT_SEE => return Some(OUT_OF_SIGHT_MODE),
            _ => {}
        }
    }
    let unrelated =
        !on_self && caster != self_id && !party.contains(caster) && !party.contains(target);
    let caster_ally = party.is_ally(caster);
    if unrelated && (caster_ally || party.is_ally(target)) {
        if let Some(mode) = ally_mode(message_num, caster_ally) {
            return Some(mode);
        }
    }
    let outsiders = unrelated && !caster_ally && !party.is_ally(target);
    if outsiders {
        let third_party = matches!(
            third_party_relation(kinds),
            Some(ActorRelation::Npc | ActorRelation::MonsterOnOther)
        );
        if third_party && message_num == MSG_READIES {
            return Some(OWN_READIES_MODE);
        }
        if third_party && MSG_STATUS_EFFECT.contains(&message_num) {
            return Some(NPC_STATUS_EFFECT_MODE);
        }
    }
    if message_num == MSG_LEARNS_SPELL && on_self {
        return Some(OWN_LEARNS_SPELL_MODE);
    }
    if message_num == MSG_TIME_LEFT && caster == self_id && on_self {
        return Some(209);
    }
    // The player's own experience line (mode 131) and own defeat line (mode 36),
    // observed in the reference solo melee loop (kuluu-next-f6s0.19).
    // The player's own skill-up lines are mode 129 in every paired trial that
    // printed one: natural rises in melee, evasion and healing magic, and GM
    // `!setskill` level lines (docs/combat-war1-hare-paired-lines-f3aa-w13-20261214.json,
    // docs/mog-house-storage-paired-observations-20261201.json).
    if caster == self_id || on_self {
        match message_num {
            MSG_EXP_GAINED => return Some(131),
            MSG_EXP_CHAIN => return Some(EXP_CHAIN_MODE),
            MSG_SKILL_RISES | MSG_SKILL_REACHES_LEVEL => return Some(129),
            _ => {}
        }
    }
    // The player parrying reads as a miss against the player
    // (docs/combat-world-nov-retrial-survey-131d-w444-20261208.json).
    if message_num == MSG_PARRIES && on_self {
        return Some(PARRY_ON_SELF_MODE);
    }
    if message_num == MSG_DEFEATS && caster == self_id && !on_self {
        return Some(36);
    }
    // The player's own death line, pink (mode 38) in the paired trial of
    // kuluu-next-f6s0.19.7.
    if message_num == MSG_PLAYER_DEFEATED_BY && (caster == self_id || on_self) {
        return Some(kuluu_snapshot::OWN_DEATH_LOG_MODE);
    }
    // Another player's death line (mode 44), observed in the paired trial of
    // kuluu-next-f6s0.19.8.
    if message_num == MSG_PLAYER_DEFEATED_BY {
        return Some(44);
    }
    // The fall line of a player: pink (mode 38) for the own character and
    // white (mode 44) for another player, from the paired trial of
    // kuluu-next-ewrr.1.
    if message_num == MSG_FALLS_TO_GROUND {
        if caster == self_id || on_self {
            return Some(kuluu_snapshot::OWN_DEATH_LOG_MODE);
        }
        if !matches!(
            kinds.caster,
            Some(EntityKind::Mob | EntityKind::Npc | EntityKind::Pet)
        ) {
            return Some(44);
        }
    }
    let by_self = caster == self_id && !on_self;
    let caster_in_party = caster != self_id && party.contains(caster);
    let target_in_party = !on_self && party.contains(target);
    match message_num {
        MSG_OBTAINS_GIL | MSG_OBTAINS_TABS if on_self => return Some(131),
        MSG_STATUS_NO_LONGER | MSG_STATUS_WEARS_OFF => return Some(191),
        _ => {}
    }
    let relation = third_party_relation(kinds);
    let monster_on_outsider = outsiders && relation == Some(ActorRelation::MonsterOnOther);
    if !on_self && !by_self {
        let member = PARTY_TABLE
            .iter()
            .find(|row| row.messages.contains(&message_num))
            .and_then(|row| {
                if caster_in_party {
                    Some(row.member_acts)
                } else {
                    target_in_party.then_some(row.on_member)
                }
            });
        let observed = member.or(match message_num {
            MSG_ADDITIONAL_MP_DRAIN if caster_in_party => Some(PARTY_MP_DRAIN_MODE),
            MSG_ADDITIONAL_MP_DRAIN if outsiders && relation == Some(ActorRelation::OtherPc) => {
                Some(OTHER_MP_DRAIN_MODE)
            }
            MSG_PARRIES if monster_on_outsider => Some(THIRD_PARTY_MISS_MODE),
            MSG_SKILL_MISS if monster_on_outsider => Some(SKILL_MISS_ON_OTHER_MODE),
            MSG_DEFEATS if caster_in_party => Some(37),
            MSG_SKILL_GAINS_EFFECT if caster == target && kinds.caster == Some(EntityKind::Mob) => {
                Some(OTHER_STATUS_GAIN_MODE)
            }
            _ => None,
        });
        if observed.is_some() {
            return observed;
        }
    }
    if by_self && message_num == MSG_SKILL_DAMAGE_SECONDARY && target_in_party {
        return Some(OWN_HIT_MODE);
    }
    table_mode(message_num, caster, target, self_id, party, kinds)
}

/// Moves the battle lines of one message onto its log mode. Lines on another
/// channel, such as a refusal on the system channel, keep it, except the
/// out-of-sight refusals, whose mode the reference observes.
pub(super) fn classify(
    lines: &mut [ChatLine],
    message_num: u16,
    caster: u32,
    target: u32,
    self_id: u32,
    party: &PartyRoster,
    kinds: impl Into<ActorKinds>,
) {
    let kinds = kinds.into();
    let Some(log_mode) = battle_log_mode(message_num, caster, target, self_id, party, kinds) else {
        return;
    };
    let relation = match log_mode {
        // A party member's line has no third-party relation.
        _ if caster != self_id && party.contains(caster) => None,
        THIRD_PARTY_HIT_MODE | THIRD_PARTY_MISS_MODE | OTHER_RESIST_MODE => {
            third_party_relation(kinds)
        }
        OWN_READIES_MODE | NPC_STATUS_EFFECT_MODE if caster != self_id => {
            third_party_relation(kinds)
        }
        // A monster's, pet's or NPC's cast on a party member shares mode 52 but is no player's.
        STARTS_CASTING_MODE | ABILITY_USE_MODE
            if caster != self_id && matches!(kinds.caster, None | Some(EntityKind::Pc)) =>
        {
            Some(ActorRelation::OtherPc)
        }
        _ => None,
    };
    for line in lines {
        let moves = line.channel == ChatChannel::Battle
            || (line.channel == ChatChannel::System
                && matches!(
                    log_mode,
                    OUT_OF_SIGHT_MODE | RESTRICTION_MODE | LIMIT_POINTS_MODE
                ));
        if moves {
            line.relation = relation;
            line.channel = ChatChannel::GameMessage {
                log_mode: Some(log_mode),
            };
        }
    }
}

/// Modes whose two rows the reference stores as one entry, whoever acts: a cast or a skill with
/// its damage, its effect or the resist (docs/party-battle-modes-implement-1462-w22-20261222.json
/// `entries`, docs/font-colors-reference-mode-table-implement-1462-w12-20261222.json `cases`).
const JOINED_MODES: [u8; 22] = [
    24,
    25,
    28,
    32,
    35,
    THIRD_PARTY_HIT_MODE,
    56,
    57,
    59,
    60,
    61,
    63,
    64,
    65,
    67,
    68,
    OTHER_RESIST_MODE,
    STATUS_ON_SELF_MODE,
    106,
    107,
    OTHER_STATUS_GAIN_MODE,
    NPC_STATUS_EFFECT_MODE,
];

/// Joins the classified lines of the player's own spell or weapon-skill
/// damage into one log entry, rows split by a line break. The reference
/// stores "casts <spell>." or "uses <skill>." and the damage line under it as
/// one mode-20 entry. A spell that recovers HP joins the same way in mode 31
/// (self), 43 (another player) or 23 (the player's cure of another). Rows that
/// all take one of [`JOINED_MODES`] join the same way: the reference holds
/// another actor's "scores a critical hit!" with its damage row, and
/// "casts <spell>." or "uses <skill>." with its damage or effect row, as one entry.
/// Other two-row messages keep one line per row.
pub(super) fn join_own_damage_entry(lines: &mut Vec<ChatLine>, message_num: u16) {
    let own_hit = ChatChannel::GameMessage {
        log_mode: Some(OWN_HIT_MODE),
    };
    let recovery = |mode: u8| ChatChannel::GameMessage {
        log_mode: Some(mode),
    };
    let other_entry = lines.len() > 1
        && JOINED_MODES
            .into_iter()
            .any(|mode| lines.iter().all(|line| line.channel == recovery(mode)));
    let chain = message_num == MSG_EXP_CHAIN
        && lines
            .iter()
            .all(|line| line.channel == recovery(EXP_CHAIN_MODE));
    let joins = other_entry
        || lines.len() > 1 && chain
        || lines.len() > 1
            && (matches!(message_num, MSG_SPELL_DAMAGE | MSG_SKILL_DAMAGE)
                && lines.iter().all(|line| line.channel == own_hit)
                || message_num == MSG_MAGIC_RECOVERS_HP
                    && [31, OTHER_RECOVER_MODE, OWN_RECOVER_OTHER_MODE]
                        .into_iter()
                        .any(|mode| lines.iter().all(|line| line.channel == recovery(mode))));
    if joins {
        join_rows(lines);
    }
}

/// Makes one log entry of several rows, split by line breaks. It takes the
/// channel and tags of the first row.
pub(super) fn join_rows(lines: &mut Vec<ChatLine>) {
    use crate::state::{ChatSpan, ChatSpanKind};
    if lines.len() < 2 {
        return;
    }
    let rows = std::mem::take(lines);
    let spanned = rows.iter().any(|row| !row.spans.is_empty());
    let text_span = |text: &str| ChatSpan {
        text: text.to_string(),
        kind: ChatSpanKind::Text,
    };
    let mut entry = ChatLine {
        text: String::new(),
        spans: Vec::new(),
        ..rows[0].clone()
    };
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            entry.text.push('\n');
            if spanned {
                entry.spans.push(text_span("\n"));
            }
        }
        if spanned && row.spans.is_empty() {
            entry.spans.push(text_span(&row.text));
        }
        entry.text.push_str(&row.text);
        entry.spans.extend(row.spans);
    }
    lines.push(entry);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: u32 = 7;
    const MOB: u32 = 0x0100_4001;
    const ALLY: u32 = 9;

    #[test]
    fn an_exp_chain_is_one_entry_and_the_players_parry_logs_as_a_miss_on_them() {
        let party = PartyRoster::default();
        assert_eq!(
            battle_log_mode(MSG_PARRIES, MOB, ME, ME, &party, None),
            Some(29)
        );
        let mut lines: Vec<ChatLine> = ["EXP chain #1!", "Me gains 240 experience points."]
            .map(|text| ChatLine::plain(ChatChannel::Battle, "Me", text))
            .into();
        classify(&mut lines, MSG_EXP_CHAIN, ME, ME, ME, &party, None);
        join_own_damage_entry(&mut lines, MSG_EXP_CHAIN);
        let [entry] = lines.as_slice() else {
            panic!("one entry: {lines:?}");
        };
        assert_eq!(entry.text, "EXP chain #1!\nMe gains 240 experience points.");
        assert_eq!(
            entry.channel,
            ChatChannel::GameMessage {
                log_mode: Some(121)
            }
        );
    }

    #[test]
    fn a_kill_and_its_rewards_take_the_killing_result() {
        let hit = crate::state::BattleResultTag {
            actor_id: ME,
            target_id: MOB,
            action: 3,
            action_kind: 1,
            index: 1,
        };
        let tagged = |tag| ChatLine {
            result: tag,
            ..Default::default()
        };
        let mut tags = DefeatTags::default();
        tags.note_action(&[tagged(Some(hit))]);
        let mut defeat = [tagged(None)];
        tags.tag_message(&mut defeat, MSG_DEFEATS, MOB);
        assert_eq!(defeat[0].result, Some(hit));
        for reward in KILL_REWARD_MESSAGES {
            let mut lines = [tagged(None)];
            tags.tag_message(&mut lines, reward, ME);
            assert_eq!(lines[0].result, Some(hit), "message {reward}");
        }
        let mut other = [tagged(None)];
        tags.tag_message(&mut other, MSG_STATUS_WEARS_OFF, ME);
        assert_eq!(other[0].result, None);
    }

    #[test]
    fn a_player_defeat_and_an_unhit_kill_stay_untagged() {
        let hit = crate::state::BattleResultTag {
            actor_id: MOB,
            target_id: ME,
            action: 4,
            action_kind: 11,
            index: 0,
        };
        let mut tags = DefeatTags::default();
        tags.note_action(&[ChatLine {
            result: Some(hit),
            ..Default::default()
        }]);
        let mut lines = [ChatLine::default()];
        tags.tag_message(&mut lines, MSG_PLAYER_DEFEATED_BY, ME);
        assert_eq!(lines[0].result, None);
        tags.tag_message(&mut lines, MSG_DEFEATS, ALLY);
        assert_eq!(lines[0].result, None, "no result hit the ally");
        tags.tag_message(&mut lines, MSG_EXP_GAINED, ME);
        assert_eq!(lines[0].result, None, "the latest kill has no result");
    }

    #[test]
    fn session_printed_lines_take_their_reference_modes() {
        let party = PartyRoster::default();
        let mode = |m| battle_log_mode(m, 0, ME, ME, &party, None);
        assert_eq!(mode(371), Some(131));
        assert_eq!(mode(78), Some(122));
        assert_eq!(mode(22), Some(122));
        for m in MSG_ITEM_UNABLE_TO_USE {
            assert_eq!(mode(m), Some(122));
        }
        for m in [314, 107, 477] {
            assert_eq!(mode(m), Some(123));
        }
        assert_eq!(mode(MSG_ITEM_NO_USE_INVENTORY), Some(123));
        assert_eq!(mode(MSG_CASTS_ON), Some(122));
        assert_eq!(
            battle_log_mode(MSG_CASTS_ON, ME, ME + 1, ME, &party, None),
            Some(122)
        );
    }

    #[test]
    fn roe_completion_reward_and_progress_lines_log_on_mode_127() {
        let party = PartyRoster::default();
        for m in MSG_ROE_LINES {
            assert_eq!(
                battle_log_mode(m, ME, ME, ME, &party, None),
                Some(127),
                "{m}"
            );
        }
        assert_eq!(
            battle_log_mode(MSG_ROE_TIMED, 0, 0, ME, &party, None),
            Some(121)
        );
    }

    #[test]
    fn moogle_segments_log_on_mode_127() {
        let party = PartyRoster::default();
        assert_eq!(
            battle_log_mode(MSG_MOG_SEGMENTS, ME, ME, ME, &party, None),
            Some(127)
        );
    }

    #[test]
    fn a_roe_start_message_logs_on_mode_121_for_any_actor() {
        let party = PartyRoster::default();
        assert_eq!(
            battle_log_mode(MSG_ROE_START, ME, ME, ME, &party, None),
            Some(121)
        );
        assert_eq!(
            battle_log_mode(MSG_ROE_START, 0, 0, 0, &party, None),
            Some(121)
        );
    }

    #[test]
    fn the_player_as_target_and_as_actor_take_the_observed_modes() {
        let mode = |message, caster, target| {
            battle_log_mode(message, caster, target, ME, &PartyRoster::default(), None)
        };
        assert_eq!(mode(MSG_HIT, MOB, ME), Some(28));
        assert_eq!(mode(MSG_CRITICAL_HIT, MOB, ME), Some(28));
        assert_eq!(mode(MSG_MISS, MOB, ME), Some(29));
        assert_eq!(mode(MSG_RECOVER_HP, ME, ME), Some(31));
        assert_eq!(mode(MSG_MAGIC_RECOVERS_HP, ME, ME), Some(31));
        assert_eq!(
            mode(MSG_MAGIC_RECOVERS_HP, ALLY, ME),
            Some(31),
            "another's healing spell"
        );
        assert_eq!(
            mode(MSG_MAGIC_RECOVERS_HP, ME, ALLY),
            Some(23),
            "own spell on another"
        );
        assert_eq!(mode(MSG_HIT, ME, MOB), Some(20));
        assert_eq!(mode(MSG_MISS, ME, MOB), Some(21));
        assert_eq!(mode(MSG_TIME_LEFT, ME, ME), Some(209));
        assert_eq!(mode(MSG_OBTAINS_GIL, ME, ME), Some(131));
        assert_eq!(mode(MSG_OBTAINS_TABS, ME, ME), Some(131));
        assert_eq!(mode(MSG_EXP_GAINED, ME, ME), Some(131));
        assert_eq!(mode(MSG_LEVEL_UP, ME, ME), Some(121));
        assert_eq!(mode(MSG_SKILL_RISES, ME, ME), Some(129));
        assert_eq!(mode(MSG_SKILL_REACHES_LEVEL, ME, ME), Some(129));
        assert_eq!(mode(MSG_DEFEATS, ME, MOB), Some(36));
        // Guard: the chat log colours this mode by the same constant.
        let own_death = Some(kuluu_snapshot::OWN_DEATH_LOG_MODE);
        assert_eq!(mode(MSG_PLAYER_DEFEATED_BY, MOB, ME), own_death);
        assert_eq!(mode(MSG_PLAYER_DEFEATED_BY, ME, MOB), own_death);
        assert_eq!(mode(MSG_PLAYER_DEFEATED_BY, MOB, ALLY), Some(44));
        assert_eq!(mode(MSG_FALLS_TO_GROUND, ME, ME), own_death);
        assert_eq!(mode(MSG_FALLS_TO_GROUND, ALLY, ALLY), Some(44));
    }

    #[test]
    fn a_level_down_line_logs_on_mode_133_for_the_player_and_others() {
        let party = PartyRoster::default();
        for (caster, target) in [(ME, ME), (MOB, ME), (ALLY, ALLY)] {
            assert_eq!(
                battle_log_mode(MSG_LEVEL_DOWN, caster, target, ME, &party, None),
                Some(133)
            );
        }
    }

    #[test]
    fn the_players_own_learn_line_logs_on_mode_129() {
        let party = PartyRoster::default();
        assert_eq!(
            battle_log_mode(MSG_LEARNS_SPELL, ME, ME, ME, &party, None),
            Some(129)
        );
        assert_eq!(
            battle_log_mode(MSG_LEARNS_SPELL, ALLY, ALLY, ME, &party, None),
            None
        );
    }

    #[test]
    fn another_players_level_up_line_logs_on_mode_121() {
        let party = PartyRoster::default();
        assert_eq!(
            battle_log_mode(MSG_LEVEL_UP, ALLY, ALLY, ME, &party, None),
            Some(121)
        );
        assert_eq!(
            battle_log_mode(MSG_LEVEL_UP, ME, ME, ME, &party, None),
            Some(121)
        );
        assert_eq!(
            battle_log_mode(MSG_LEVEL_UP, ALLY, ALLY, 0, &party, None),
            Some(121)
        );
        assert_eq!(
            battle_log_mode(MSG_EXP_GAINED, ALLY, ALLY, ME, &party, None),
            None
        );
    }

    #[test]
    fn a_defeat_message_moves_ahead_of_the_killing_action_packet() {
        use ffxi_proto::framing::SubPacket;
        use ffxi_proto::map::s2c;
        let mut defeat = [0u8; 24];
        defeat[20..22].copy_from_slice(&MSG_PLAYER_DEFEATED_BY.to_le_bytes());
        let mut other = [0u8; 24];
        other[20..22].copy_from_slice(&MSG_EXP_GAINED.to_le_bytes());
        let sub = |opcode, data: &'static [u8]| SubPacket {
            opcode,
            sequence: 0,
            data,
        };
        let defeat: &'static [u8] = Box::leak(Box::new(defeat));
        let other: &'static [u8] = Box::leak(Box::new(other));
        let action: &'static [u8] = &[0u8; 8];
        let earlier_action: &'static [u8] = &[1u8; 8];
        let opcodes = |subs: Vec<SubPacket<'_>>| subs.iter().map(|s| s.opcode).collect::<Vec<_>>();
        let ordered = defeat_messages_first(vec![
            sub(s2c::BATTLE_MESSAGE, other),
            sub(s2c::BATTLE2, action),
            sub(s2c::BATTLE_MESSAGE, defeat),
            sub(s2c::BATTLE_MESSAGE, other),
        ]);
        assert_eq!(ordered[0].data, other);
        assert_eq!(ordered[1].data, defeat);
        assert_eq!(ordered[2].opcode, s2c::BATTLE2);
        assert_eq!(ordered[3].data, other);
        let untouched = vec![sub(s2c::BATTLE2, action), sub(s2c::BATTLE_MESSAGE, other)];
        assert_eq!(
            opcodes(defeat_messages_first(untouched)),
            [s2c::BATTLE2, s2c::BATTLE_MESSAGE]
        );
        let ordered = defeat_messages_first(vec![
            sub(s2c::BATTLE2, earlier_action),
            sub(s2c::BATTLE2, action),
            sub(s2c::BATTLE_MESSAGE, defeat),
        ]);
        assert_eq!(ordered[0].data, earlier_action);
        assert_eq!(ordered[1].data, defeat);
        assert_eq!(ordered[2].data, action);
        let defeat_first = vec![sub(s2c::BATTLE_MESSAGE, defeat), sub(s2c::BATTLE2, action)];
        assert_eq!(
            opcodes(defeat_messages_first(defeat_first)),
            [s2c::BATTLE_MESSAGE, s2c::BATTLE2]
        );
    }

    /// Two GM replies in one datagram, each with its message ahead of its 0x017 text. The
    /// 0x029 between them prints after the lines that were already waiting.
    #[test]
    fn interleaved_messages_print_after_the_chat_lines_in_arrival_order() {
        use ffxi_proto::map::s2c;
        let body = [0u8; 24];
        let subs = [
            s2c::BATTLE_MESSAGE2,
            s2c::CHAT,
            super::super::ZONE_MESSAGE_OPCODES[0],
            s2c::BATTLE_MESSAGE,
            s2c::BATTLE_MESSAGE2,
            s2c::CHAT,
        ]
        .iter()
        .zip(0..)
        .map(|(&opcode, sequence)| ffxi_proto::framing::SubPacket {
            opcode,
            sequence,
            data: &body,
        })
        .collect();
        let order: Vec<u16> = log_order(subs).iter().map(|sub| sub.sequence).collect();
        assert_eq!(order, [1, 0, 2, 3, 5, 4]);
    }

    #[test]
    fn a_refused_rare_take_logs_its_result_before_the_item_message() {
        use ffxi_proto::map::{pbx, s2c};
        let mut item_ex = [0u8; 16];
        item_ex[6..8].copy_from_slice(&MSG_STD_ITEM_EX.to_le_bytes());
        let get = |box_no: crate::state::DeliveryBoxNo, result: u8| {
            let mut data = [0u8; 16];
            data[0] = pbx::command::GET;
            data[1] = box_no.wire() as u8;
            data[8] = result;
            data
        };
        let order = |message: &[u8], reply: &[u8]| -> Vec<u16> {
            let subs = [(s2c::MESSAGE, message), (s2c::PBX_RESULT, reply)]
                .into_iter()
                .map(|(opcode, data)| ffxi_proto::framing::SubPacket {
                    opcode,
                    sequence: 0,
                    data,
                })
                .collect();
            log_order(subs).iter().map(|sub| sub.opcode).collect()
        };
        let incoming = crate::state::DeliveryBoxNo::Incoming;
        let refused = get(incoming, pbx::result::TAKE_FAILED);
        let taken = get(incoming, pbx::result::OK);
        assert_eq!(order(&item_ex, &refused), [s2c::PBX_RESULT, s2c::MESSAGE]);
        assert_eq!(order(&item_ex, &taken), [s2c::MESSAGE, s2c::PBX_RESULT]);
        assert_eq!(order(&[0u8; 16], &refused), [s2c::MESSAGE, s2c::PBX_RESULT]);
    }

    #[test]
    fn a_system_message_after_a_zone_message_keeps_that_order() {
        use ffxi_proto::map::s2c;
        let body = [0u8; 24];
        let subs = [
            s2c::SYSTEMMES,
            super::super::ZONE_MESSAGE_OPCODES[0],
            s2c::SYSTEMMES,
            s2c::CHAT,
        ]
        .iter()
        .zip(0..)
        .map(|(&opcode, sequence)| ffxi_proto::framing::SubPacket {
            opcode,
            sequence,
            data: &body,
        })
        .collect();
        let order: Vec<u16> = log_order(subs).iter().map(|sub| sub.sequence).collect();
        assert_eq!(order, [0, 1, 2, 3]);
    }

    #[test]
    fn an_event_start_releases_the_held_zone_line() {
        use ffxi_proto::map::s2c;
        let body = [0u8; 24];
        let order = |opcodes: &[u16]| -> Vec<u16> {
            let subs = opcodes
                .iter()
                .zip(0..)
                .map(|(&opcode, sequence)| ffxi_proto::framing::SubPacket {
                    opcode,
                    sequence,
                    data: &body,
                })
                .collect();
            log_order(subs).iter().map(|sub| sub.opcode).collect()
        };
        let line = super::super::ZONE_MESSAGE_OPCODES[0];
        for event in [s2c::EVENT, s2c::EVENTSTR, s2c::EVENTNUM] {
            assert_eq!(order(&[line, event]), [line, event]);
            assert_eq!(order(&[line, s2c::CHAT, event]), [s2c::CHAT, line, event]);
        }
    }

    #[test]
    fn only_a_0x02d_that_is_no_defeat_waits_for_the_log_tail() {
        use ffxi_proto::map::s2c;
        let body = |message: u16| {
            let mut data = [0u8; 24];
            data[20..22].copy_from_slice(&message.to_le_bytes());
            data
        };
        let sub = |opcode: u16, data: &'static [u8; 24]| ffxi_proto::framing::SubPacket {
            opcode,
            sequence: 0,
            data,
        };
        let exp: &'static [u8; 24] = Box::leak(Box::new(body(0)));
        let defeat: &'static [u8; 24] = Box::leak(Box::new(body(MSG_PLAYER_DEFEATED_BY)));
        assert!(waits_for_log_tail(&sub(s2c::BATTLE_MESSAGE2, exp)));
        assert!(!waits_for_log_tail(&sub(s2c::BATTLE_MESSAGE2, defeat)));
        assert!(!waits_for_log_tail(&sub(s2c::BATTLE_MESSAGE, exp)));
    }

    #[test]
    fn status_gains_split_by_target_and_endings_share_one_mode() {
        let mode = |message, caster, target| {
            battle_log_mode(message, caster, target, ME, &PartyRoster::default(), None)
        };
        assert_eq!(mode(MSG_STATUS_GAIN, ME, ME), Some(101));
        assert_eq!(mode(MSG_STATUS_GAIN, ALLY, ALLY), Some(111));
        assert_eq!(mode(MSG_STATUS_GAIN, MOB, MOB), Some(111));
        for end in [MSG_STATUS_NO_LONGER, MSG_STATUS_WEARS_OFF] {
            assert_eq!(mode(end, ME, ME), Some(191));
            assert_eq!(mode(end, ALLY, ALLY), Some(191));
            // The issuer of a GM effect receives the ending with itself as caster.
            assert_eq!(mode(end, ME, ALLY), Some(191));
        }
    }

    #[test]
    fn a_call_for_help_line_logs_on_mode_16_for_any_caller() {
        let party = PartyRoster::default();
        assert_eq!(battle_log_mode(19, ME, ME, ME, &party, None), Some(16));
        assert_eq!(battle_log_mode(19, 77, 77, ME, &party, None), Some(16));
    }

    #[test]
    fn level_sync_deactivation_rows_are_mode_122() {
        let mode = battle_log_mode(
            MSG_LEVEL_SYNC_DEACTIVATION,
            ME,
            ME,
            ME,
            &PartyRoster::default(),
            None,
        );
        assert_eq!(mode, Some(122));
    }

    #[test]
    fn unobserved_cases_stay_unclassified() {
        let mode = |message, caster, target| {
            battle_log_mode(message, caster, target, ME, &PartyRoster::default(), None)
        };
        assert_eq!(mode(MSG_HIT, ALLY, MOB), None, "third parties");
        assert_eq!(
            mode(MSG_RECOVER_HP, ME, ALLY),
            Some(23),
            "own cast on another"
        );
        assert_eq!(mode(MSG_MAGIC_RECOVERS_HP, ALLY, ALLY), Some(43));
        assert_eq!(mode(MSG_RECOVER_HP, ALLY, ALLY), Some(43));
        assert_eq!(mode(99, ME, MOB), None, "another message");
        assert_eq!(mode(MSG_OBTAINS_GIL, ALLY, ALLY), None, "another's reward");
        assert_eq!(
            mode(MSG_SKILL_RISES, ALLY, ALLY),
            None,
            "another's skill-up"
        );
        assert_eq!(
            battle_log_mode(MSG_HIT, MOB, 0, 0, &PartyRoster::default(), None),
            None,
            "no player id yet"
        );
    }

    #[test]
    fn only_battle_lines_move_to_the_mode() {
        let line = |channel| ChatLine {
            channel,
            sender: String::new(),
            text: String::new(),
            server_ts: 0,
            spans: Vec::new(),
            relation: None,
            result: None,
            battle: None,
        };
        let mut lines = [line(ChatChannel::Battle), line(ChatChannel::System)];
        classify(
            &mut lines,
            MSG_HIT,
            MOB,
            ME,
            ME,
            &PartyRoster::default(),
            None,
        );
        assert_eq!(
            lines[0].channel,
            ChatChannel::GameMessage { log_mode: Some(28) }
        );
        assert_eq!(lines[1].channel, ChatChannel::System);
        let mut other = [line(ChatChannel::Battle)];
        classify(
            &mut other,
            MSG_HIT,
            ALLY,
            MOB,
            ME,
            &PartyRoster::default(),
            None,
        );
        assert_eq!(other[0].channel, ChatChannel::Battle);
    }

    #[test]
    fn a_party_members_lines_take_the_observer_modes() {
        let mut party = PartyRoster::default();
        party.replace([(ME, 0), (ALLY, 0)], ME);
        let mode =
            |message, caster, target| battle_log_mode(message, caster, target, ME, &party, None);
        assert_eq!(mode(MSG_HIT, ALLY, MOB), Some(25));
        assert_eq!(mode(MSG_SPELL_DAMAGE, ALLY, MOB), Some(25));
        assert_eq!(mode(MSG_HIT, MOB, ALLY), Some(32));
        assert_eq!(mode(MSG_SPELL_DAMAGE, MOB, ALLY), Some(32));
        assert_eq!(mode(MSG_DEFEATS, ALLY, MOB), Some(37));
        // The player's own lines keep their own modes.
        assert_eq!(mode(MSG_HIT, ME, MOB), Some(20));
        assert_eq!(mode(MSG_HIT, MOB, ME), Some(28));
        assert_eq!(mode(MSG_MISS, ALLY, MOB), Some(26));
        assert_eq!(mode(MSG_MISS, MOB, ALLY), Some(33));
    }

    #[test]
    fn a_monster_area_skill_takes_the_hit_mode_of_each_target() {
        let mut party = PartyRoster::default();
        party.replace([(ME, 0), (ALLY, 0)], ME);
        let mode =
            |message, caster, target| battle_log_mode(message, caster, target, ME, &party, None);
        assert_eq!(mode(MSG_SKILL_DAMAGE, MOB, ME), Some(28));
        assert_eq!(mode(MSG_SKILL_DAMAGE_SECONDARY, MOB, ME), Some(28));
        assert_eq!(mode(MSG_SKILL_DAMAGE, MOB, ALLY), Some(32));
        assert_eq!(mode(MSG_SKILL_DAMAGE_SECONDARY, MOB, ALLY), Some(32));
        assert_eq!(mode(MSG_SKILL_DAMAGE, ALLY, MOB), Some(25));
    }

    #[test]
    fn an_outsider_stays_unclassified_and_a_cleared_roster_forgets_members() {
        let mut party = PartyRoster::default();
        party.insert(ALLY);
        assert_eq!(battle_log_mode(MSG_HIT, 11, MOB, ME, &party, None), None);
        party.clear();
        assert_eq!(battle_log_mode(MSG_HIT, ALLY, MOB, ME, &party, None), None);
    }

    #[test]
    fn a_third_party_hit_or_miss_takes_modes_40_and_41_with_the_actor_relation() {
        const STRANGER: u32 = 21;
        const OTHER_MOB: u32 = 0x0100_4002;
        let party = PartyRoster::default();
        let mode = |message, caster, target, kind| {
            battle_log_mode(message, caster, target, ME, &party, Some(kind))
        };
        for hit in [MSG_HIT, MSG_CRITICAL_HIT] {
            assert_eq!(mode(hit, STRANGER, MOB, EntityKind::Pc), Some(40));
            assert_eq!(mode(hit, MOB, STRANGER, EntityKind::Mob), Some(40));
        }
        assert_eq!(mode(MSG_MISS, STRANGER, MOB, EntityKind::Pc), Some(41));
        assert_eq!(mode(MSG_MISS, MOB, STRANGER, EntityKind::Mob), Some(41));
        assert_eq!(mode(MSG_HIT, MOB, OTHER_MOB, EntityKind::Mob), Some(40));
        // Pets, NPCs and unknown entities have no relation to filter on.
        for kind in [EntityKind::Pet, EntityKind::Npc, EntityKind::Other] {
            assert_eq!(mode(MSG_HIT, STRANGER, MOB, kind), None, "{kind:?}");
        }
        assert_eq!(
            battle_log_mode(MSG_HIT, STRANGER, MOB, ME, &party, None),
            None
        );
        // The player's own lines keep their modes whatever the kind says.
        assert_eq!(mode(MSG_HIT, ME, MOB, EntityKind::Pc), Some(20));
        assert_eq!(mode(MSG_MISS, MOB, ME, EntityKind::Mob), Some(29));
    }

    #[test]
    fn a_third_party_two_row_entry_joins_and_paralysis_logs_on_mode_122() {
        let party = PartyRoster::default();
        let other = 21;
        let row = |text: &str| ChatLine {
            channel: ChatChannel::Battle,
            text: text.into(),
            ..Default::default()
        };
        let mut lines = vec![
            row("The Funguar uses Frogkick."),
            row("The Soldier takes 12 points of damage."),
        ];
        let kinds = ActorKinds {
            caster: Some(EntityKind::Mob),
            target: Some(EntityKind::Mob),
        };
        classify(&mut lines, MSG_SKILL_DAMAGE, MOB, other, ME, &party, kinds);
        join_own_damage_entry(&mut lines, MSG_SKILL_DAMAGE);
        let [entry] = lines.as_slice() else {
            panic!("one entry: {lines:?}");
        };
        assert_eq!(
            entry.text,
            "The Funguar uses Frogkick.\nThe Soldier takes 12 points of damage."
        );
        assert_eq!(
            entry.channel,
            ChatChannel::GameMessage { log_mode: Some(40) }
        );
        assert_eq!(
            battle_log_mode(MSG_IS_PARALYZED, MOB, other, ME, &party, None),
            Some(122)
        );
        assert_eq!(
            battle_log_mode(MSG_TARGET_IS_PARALYZED, MOB, other, ME, &party, None),
            Some(122)
        );
    }

    #[test]
    fn classify_stamps_the_relation_on_third_party_lines_only() {
        let line = |channel| ChatLine {
            channel,
            ..Default::default()
        };
        let party = PartyRoster::default();
        let run = |message, caster, target, kind| {
            let mut lines = [line(ChatChannel::Battle)];
            classify(&mut lines, message, caster, target, ME, &party, kind);
            let [line] = lines;
            line
        };
        let pc_hit = run(MSG_HIT, 21, MOB, Some(EntityKind::Pc));
        assert_eq!(
            pc_hit.channel,
            ChatChannel::GameMessage { log_mode: Some(40) }
        );
        assert_eq!(pc_hit.relation, Some(ActorRelation::OtherPc));
        let mob_miss = run(MSG_MISS, MOB, 21, Some(EntityKind::Mob));
        assert_eq!(
            mob_miss.channel,
            ChatChannel::GameMessage { log_mode: Some(41) }
        );
        assert_eq!(mob_miss.relation, Some(ActorRelation::MonsterOnOther));
        let own = run(MSG_HIT, ME, MOB, Some(EntityKind::Pc));
        assert_eq!(own.relation, None);
    }

    /// docs/additional-effect-chat-modes-implement-b978-w21-20261222.json: the
    /// modes of (player, member, outsider) hitting a monster, then of the
    /// monster hitting each of them. None is a case that was not observed. The
    /// member's 185 and 188 come from docs/party-battle-modes-implement-1462-w22-20261222.json.
    #[test]
    fn additional_effects_and_monster_skills_take_the_observed_modes() {
        const STRANGER: u32 = 21;
        type Modes = [Option<u8>; 3];
        let mut party = PartyRoster::default();
        party.replace([(ME, 0), (ALLY, 0)], ME);
        let cases: [(u16, Modes, Modes); 5] = [
            (
                229,
                [Some(20), Some(25), Some(40)],
                [Some(28), Some(32), Some(40)],
            ),
            (162, [None, Some(34), Some(42)], [None, None, None]),
            (
                185,
                [Some(20), Some(25), Some(40)],
                [Some(28), Some(32), Some(40)],
            ),
            (
                188,
                [Some(114), Some(114), Some(114)],
                [Some(104), Some(109), Some(114)],
            ),
            (70, [None, None, None], [Some(29), None, Some(41)]),
        ];
        for (message, hitting, hit) in cases {
            for (index, who) in [ME, ALLY, STRANGER].into_iter().enumerate() {
                let by_pc = kinds(EntityKind::Pc, EntityKind::Mob);
                let by_mob = kinds(EntityKind::Mob, EntityKind::Pc);
                assert_eq!(
                    battle_log_mode(message, who, MOB, ME, &party, by_pc),
                    hitting[index],
                    "{message} from {who}"
                );
                assert_eq!(
                    battle_log_mode(message, MOB, who, ME, &party, by_mob),
                    hit[index],
                    "{message} on {who}"
                );
            }
        }
    }

    /// docs/font-colors-reference-mode-table-implement-1462-w12-20261222.json,
    /// one row for each case: message, you affected, two outside characters,
    /// you acting on an outside character.
    #[test]
    fn outside_characters_take_the_reference_mode_table() {
        const H: u32 = 26;
        const K: u32 = 10;
        let table: [(u16, u8, u8, u8); 25] = [
            (1, 28, 40, 20),
            (15, 29, 41, 21),
            (67, 28, 40, 20),
            (2, 28, 40, 20),
            (7, 31, 43, 23),
            (24, 31, 43, 23),
            (25, 31, 43, 23),
            (185, 28, 40, 20),
            (188, 104, 114, 114),
            (100, 101, 111, 101),
            (119, 57, 65, 65),
            (85, 59, 69, 67),
            (189, 59, 69, 67),
            (283, 59, 69, 67),
            (230, 56, 64, 64),
            (266, 56, 64, 64),
            (236, 57, 65, 65),
            (237, 57, 65, 65),
            (127, 102, 112, 112),
            (277, 102, 112, 112),
            (280, 101, 111, 111),
            (242, 102, 112, 112),
            (327, 52, 52, 50),
            (43, 100, 110, 110),
            (101, 101, 111, 101),
        ];
        let party = PartyRoster::default();
        let mode = |message, caster, target| {
            let pcs = kinds(EntityKind::Pc, EntityKind::Pc);
            battle_log_mode(message, caster, target, ME, &party, pcs)
        };
        for (message, on_you, others, by_you) in table {
            assert_eq!(mode(message, H, ME), Some(on_you), "{message} on you");
            assert_eq!(mode(message, H, K), Some(others), "{message} others");
            assert_eq!(mode(message, K, H), Some(others), "{message} others");
            assert_eq!(mode(message, ME, H), Some(by_you), "{message} by you");
        }
    }

    #[test]
    fn a_monsters_lines_on_a_stranger_stay_outside_the_table() {
        const STRANGER: u32 = 21;
        let mut party = PartyRoster::default();
        party.replace([(ME, 0), (ALLY, 0)], ME);
        for message in [25, 100, 85, 230, 236] {
            assert_eq!(
                battle_log_mode(message, MOB, STRANGER, ME, &party, Some(EntityKind::Mob)),
                (message == 25).then_some(43),
                "{message} from a monster"
            );
        }
    }

    /// The matrix of docs/party-battle-modes-implement-1462-w22-20261222.json.
    #[test]
    fn party_member_lines_take_their_observed_modes() {
        const MEMBER: u32 = 2;
        let mut party = PartyRoster::default();
        party.replace([(ME, 0), (MEMBER, 0)], ME);
        let mode = |message, caster, target| {
            battle_log_mode(
                message,
                caster,
                target,
                ME,
                &party,
                kinds(EntityKind::Pc, EntityKind::Mob),
            )
        };
        // message, member on monster, monster on member, member on self,
        // member on the player, player on member.
        #[rustfmt::skip]
        let table = [
            (1, 25, 32, 25, 28, 20), (15, 26, 33, 26, 29, 21), (67, 25, 32, 25, 28, 20),
            (2, 25, 32, 25, 28, 20), (7, 24, 35, 24, 31, 23), (24, 24, 35, 24, 31, 23),
            (25, 24, 35, 24, 31, 23), (185, 25, 32, 25, 28, 20), (264, 25, 32, 25, 28, 20),
            (188, 114, 109, 114, 104, 114), (100, 106, 106, 106, 101, 101),
            (119, 65, 61, 65, 57, 65), (85, 68, 63, 68, 59, 67), (189, 68, 63, 68, 59, 67),
            (283, 68, 63, 68, 59, 67), (230, 64, 60, 64, 56, 64), (266, 64, 60, 64, 56, 64),
            (236, 65, 61, 65, 57, 65), (237, 65, 61, 65, 57, 65), (127, 112, 107, 112, 102, 112),
            (277, 112, 107, 112, 102, 112), (280, 111, 106, 111, 101, 111),
            (242, 112, 107, 112, 102, 112), (327, 51, 52, 51, 52, 50), (43, 110, 105, 110, 100, 110),
        ];
        for (message, on_mob, from_mob, on_self, on_me, from_me) in table {
            assert_eq!(mode(message, MEMBER, MOB), Some(on_mob), "{message} K>M");
            assert_eq!(mode(message, MOB, MEMBER), Some(from_mob), "{message} M>K");
            assert_eq!(
                mode(message, MEMBER, MEMBER),
                Some(on_self),
                "{message} K>K"
            );
            assert_eq!(mode(message, MEMBER, ME), Some(on_me), "{message} K>O");
            assert_eq!(mode(message, ME, MEMBER), Some(from_me), "{message} O>K");
        }
    }

    #[test]
    fn a_party_members_cast_and_effect_rows_are_one_entry_without_a_relation() {
        let mut party = PartyRoster::default();
        party.replace([(ME, 0), (FRIEND, 0)], ME);
        let line = |text: &str| ChatLine {
            channel: ChatChannel::Battle,
            text: text.into(),
            ..Default::default()
        };
        let mut lines = vec![line("A casts Slow."), line("B is paralyzed.")];
        let sides = kinds(EntityKind::Pc, EntityKind::Mob);
        classify(&mut lines, 236, FRIEND, MOB, ME, &party, sides);
        join_own_damage_entry(&mut lines, 236);
        assert_eq!(lines.len(), 1);
        assert_eq!(
            lines[0].channel,
            ChatChannel::GameMessage { log_mode: Some(65) }
        );
        assert_eq!(lines[0].relation, None);
    }

    #[test]
    fn a_cast_and_its_effect_or_resist_are_one_entry_in_every_relation() {
        const STRANGER: u32 = 30;
        const OTHER: u32 = 31;
        let mut party = PartyRoster::default();
        party.replace([(ME, 0), (FRIEND, 0)], ME);
        let row = |text: &str| ChatLine {
            channel: ChatChannel::Battle,
            text: text.into(),
            ..Default::default()
        };
        let sides = kinds(EntityKind::Pc, EntityKind::Pc);
        let [gains, afflicts] = [MSG_CAST_GAINS[0], MSG_CAST_AFFLICTS[0]];
        for (message, caster, target, mode) in [
            (gains, FRIEND, ME, 56),
            (gains, ME, ME, 56),
            (afflicts, FRIEND, ME, 57),
            (MSG_RESIST, FRIEND, ME, 59),
            (MSG_NO_EFFECT, FRIEND, ME, 59),
            (MSG_RESIST, ME, FRIEND, 67),
            (MSG_RESIST, STRANGER, OTHER, OTHER_RESIST_MODE),
        ] {
            let mut lines = vec![row("A casts X."), row("B is changed.")];
            classify(&mut lines, message, caster, target, ME, &party, sides);
            join_own_damage_entry(&mut lines, message);
            let case = format!("message {message} from {caster} on {target}");
            assert_eq!(lines.len(), 1, "{case}");
            assert_eq!(lines[0].text, "A casts X.\nB is changed.", "{case}");
            let log_mode = Some(mode);
            assert_eq!(
                lines[0].channel,
                ChatChannel::GameMessage { log_mode },
                "{case}"
            );
        }
    }

    #[test]
    fn starts_casting_and_ability_use_lines_take_modes_52_and_65() {
        const STRANGER: u32 = 21;
        let mut party = PartyRoster::default();
        party.replace([(ME, 0), (ALLY, 0)], ME);
        let mode =
            |message, caster, kind| battle_log_mode(message, caster, MOB, ME, &party, Some(kind));
        assert_eq!(mode(MSG_STARTS_CASTING, ME, EntityKind::Pc), Some(50));
        assert_eq!(mode(MSG_USES_ABILITY_ON, ME, EntityKind::Pc), Some(65));
        assert_eq!(mode(MSG_STARTS_CASTING, STRANGER, EntityKind::Pc), Some(52));
        assert_eq!(
            mode(MSG_USES_ABILITY_ON, STRANGER, EntityKind::Pc),
            Some(65)
        );
        assert_eq!(mode(MSG_STARTS_CASTING, ALLY, EntityKind::Pc), Some(51));
        // Monsters, pets and NPCs were not observed.
        for kind in [EntityKind::Mob, EntityKind::Npc, EntityKind::Pet] {
            assert_eq!(mode(MSG_STARTS_CASTING, STRANGER, kind), None, "{kind:?}");
            assert_eq!(mode(MSG_USES_ABILITY_ON, STRANGER, kind), None, "{kind:?}");
        }
        assert_eq!(
            battle_log_mode(MSG_STARTS_CASTING, STRANGER, MOB, ME, &party, None),
            None
        );
    }

    /// A monster's cast on a party member keeps its mode but is not labelled another player's.
    #[test]
    fn a_monster_casting_on_a_party_member_is_not_another_player() {
        let mut party = PartyRoster::default();
        party.replace([(ME, 0), (ALLY, 0)], ME);
        let mut lines = [ChatLine {
            channel: ChatChannel::Battle,
            ..Default::default()
        }];
        let kinds = ActorKinds {
            caster: Some(EntityKind::Mob),
            target: Some(EntityKind::Pc),
        };
        classify(&mut lines, MSG_STARTS_CASTING, MOB, ALLY, ME, &party, kinds);
        assert_ne!(lines[0].relation, Some(ActorRelation::OtherPc));
    }

    /// The player's own plain "uses <ability>." lines take mode 101, white.
    #[test]
    fn own_plain_ability_use_lines_take_mode_101() {
        let party = PartyRoster::default();
        for message in [100, 101, 116] {
            assert_eq!(
                battle_log_mode(message, ME, ME, ME, &party, None),
                Some(101),
                "message {message}"
            );
            let mut lines = [ChatLine {
                channel: ChatChannel::Battle,
                ..Default::default()
            }];
            classify(&mut lines, message, ME, ME, ME, &party, None);
            assert_eq!(
                lines[0].channel,
                ChatChannel::GameMessage {
                    log_mode: Some(101)
                }
            );
        }
    }

    #[test]
    fn classify_marks_only_another_characters_special_action_lines() {
        let party = PartyRoster::default();
        let run = |message, caster, kind| {
            let mut lines = [ChatLine {
                channel: ChatChannel::Battle,
                ..Default::default()
            }];
            classify(&mut lines, message, caster, MOB, ME, &party, kind);
            let [line] = lines;
            line
        };
        let own = run(MSG_STARTS_CASTING, ME, Some(EntityKind::Pc));
        assert_eq!(own.channel, ChatChannel::GameMessage { log_mode: Some(50) });
        assert_eq!(own.relation, None);
        let other = run(MSG_USES_ABILITY_ON, 21, Some(EntityKind::Pc));
        assert_eq!(
            other.channel,
            ChatChannel::GameMessage { log_mode: Some(65) }
        );
        assert_eq!(other.relation, Some(ActorRelation::OtherPc));
        let monster = run(MSG_STARTS_CASTING, MOB, Some(EntityKind::Mob));
        assert_eq!(monster.channel, ChatChannel::Battle);
    }

    #[test]
    fn own_offensive_cast_readies_and_out_of_sight_lines_take_the_paired_modes() {
        let party = PartyRoster::default();
        let kinds = |target| ActorKinds {
            caster: Some(EntityKind::Pc),
            target: Some(target),
        };
        let mode = |message, caster, target, target_kind| {
            battle_log_mode(message, caster, target, ME, &party, kinds(target_kind))
        };
        assert_eq!(mode(MSG_STARTS_CASTING, ME, MOB, EntityKind::Mob), Some(50));
        assert_eq!(mode(MSG_STARTS_CASTING, ME, ME, EntityKind::Pc), Some(52));
        assert_eq!(mode(MSG_STARTS_CASTING, 21, MOB, EntityKind::Mob), Some(52));
        assert_eq!(mode(MSG_READIES, ME, MOB, EntityKind::Mob), Some(110));
        assert_eq!(mode(MSG_UNABLE_TO_SEE, ME, MOB, EntityKind::Mob), Some(122));
        assert_eq!(mode(MSG_CANNOT_SEE, ME, MOB, EntityKind::Mob), Some(122));
        assert_eq!(mode(MSG_SPELL_DAMAGE, ME, MOB, EntityKind::Mob), Some(20));
        assert_eq!(mode(MSG_SKILL_DAMAGE, ME, MOB, EntityKind::Mob), Some(20));
        // Another's refusals were not observed.
        assert_eq!(mode(MSG_READIES, MOB, ME, EntityKind::Pc), Some(100));
        assert_eq!(mode(MSG_UNABLE_TO_SEE, 21, MOB, EntityKind::Mob), None);
    }

    #[test]
    fn an_out_of_sight_refusal_leaves_the_system_channel_for_mode_122() {
        let mut lines = [ChatLine {
            channel: ChatChannel::System,
            ..Default::default()
        }];
        classify(
            &mut lines,
            MSG_UNABLE_TO_SEE,
            ME,
            MOB,
            ME,
            &PartyRoster::default(),
            None,
        );
        assert_eq!(
            lines[0].channel,
            ChatChannel::GameMessage {
                log_mode: Some(122)
            }
        );
    }

    #[test]
    fn own_spell_and_weapon_skill_damage_is_one_mode_20_entry() {
        use crate::state::{ChatSpan, ChatSpanKind};
        let row = |text: &str| ChatLine {
            channel: ChatChannel::Battle,
            sender: "Shadecheck".into(),
            text: text.into(),
            spans: vec![ChatSpan {
                text: text.into(),
                kind: ChatSpanKind::Text,
            }],
            ..Default::default()
        };
        let party = PartyRoster::default();
        for (message, first) in [
            (MSG_SPELL_DAMAGE, "Shadecheck casts Stone."),
            (MSG_SKILL_DAMAGE, "Shadecheck uses Fast Blade."),
        ] {
            let mut lines = vec![
                row(first),
                row("The Wild Rabbit takes 16 points of damage."),
            ];
            classify(&mut lines, message, ME, MOB, ME, &party, None);
            join_own_damage_entry(&mut lines, message);
            let [entry] = lines.as_slice() else {
                panic!("one entry: {lines:?}");
            };
            let text = format!("{first}\nThe Wild Rabbit takes 16 points of damage.");
            assert_eq!(entry.text, text);
            assert_eq!(
                entry
                    .spans
                    .iter()
                    .map(|s| s.text.as_str())
                    .collect::<String>(),
                text
            );
            assert_eq!(
                entry.channel,
                ChatChannel::GameMessage { log_mode: Some(20) }
            );
        }
        // A monster's skill on the player joins too, in mode 28
        // (docs/monster-skill-log-entries-and-row-36-implement-1462-w43-20261222.json).
        let mut lines = vec![
            row("The Wild Rabbit uses Foot Kick."),
            row("Shadecheck takes 5 points of damage."),
        ];
        classify(&mut lines, MSG_SKILL_DAMAGE, MOB, ME, ME, &party, None);
        join_own_damage_entry(&mut lines, MSG_SKILL_DAMAGE);
        let [entry] = lines.as_slice() else {
            panic!("one entry: {lines:?}");
        };
        assert_eq!(
            entry.text,
            "The Wild Rabbit uses Foot Kick.\nShadecheck takes 5 points of damage."
        );
        assert_eq!(
            entry.channel,
            ChatChannel::GameMessage { log_mode: Some(28) }
        );
    }

    #[test]
    fn a_cure_joins_its_cast_and_recovery_lines_for_self_and_others() {
        let party = PartyRoster::default();
        for (caster, mode) in [(ME, 31), (ALLY, 43)] {
            let row = |text: &str| ChatLine {
                channel: ChatChannel::Battle,
                sender: String::new(),
                text: text.into(),
                server_ts: 0,
                spans: Vec::new(),
                relation: None,
                result: None,
                battle: None,
            };
            let mut lines = vec![row("X casts Cure."), row("X recovers 32 HP.")];
            classify(
                &mut lines,
                MSG_MAGIC_RECOVERS_HP,
                caster,
                caster,
                ME,
                &party,
                None,
            );
            join_own_damage_entry(&mut lines, MSG_MAGIC_RECOVERS_HP);
            let [entry] = lines.as_slice() else {
                panic!("one entry: {lines:?}");
            };
            assert_eq!(entry.text, "X casts Cure.\nX recovers 32 HP.");
            assert_eq!(
                entry.channel,
                ChatChannel::GameMessage {
                    log_mode: Some(mode)
                }
            );
        }
    }

    const FRIEND: u32 = 21;
    const SOLDIER: u32 = 0x0100_4010;
    const SPORE_MSG: u16 = 242;

    fn kinds(caster: EntityKind, target: EntityKind) -> ActorKinds {
        ActorKinds {
            caster: Some(caster),
            target: Some(target),
        }
    }

    /// A 0x0C8 party table carries each member's party number, so an
    /// alliance member of another party is an ally and not a party member.
    #[test]
    fn a_party_table_tells_alliance_members_from_party_members() {
        const UNPLACED: u32 = 23;
        let mut party = PartyRoster::default();
        party.replace(
            [
                (ME, 1),
                (ALLY, 1),
                (FRIEND, 0),
                (UNPLACED, ffxi_proto::decode::NO_PARTY),
            ],
            ME,
        );
        assert!(party.contains(ALLY));
        assert!(!party.contains(FRIEND));
        assert!(party.is_ally(FRIEND));
        assert!(
            party.contains(UNPLACED),
            "an unknown party number counts as party"
        );
        party.replace([(ALLY, 2), (FRIEND, 0)], ME);
        assert!(
            party.contains(FRIEND),
            "no own entry leaves no party to compare"
        );
    }

    #[test]
    fn alliance_members_take_the_ally_modes_and_party_members_keep_theirs() {
        let mut party = PartyRoster::default();
        party.set_party(ME, 0, true);
        party.set_party(ALLY, 0, false);
        party.set_party(FRIEND, 1, false);
        let mode = |message, caster, target| {
            battle_log_mode(
                message,
                caster,
                target,
                ME,
                &party,
                kinds(EntityKind::Pc, EntityKind::Mob),
            )
        };
        assert_eq!(mode(MSG_HIT, FRIEND, MOB), Some(163));
        assert_eq!(mode(MSG_SPELL_DAMAGE, FRIEND, MOB), Some(163));
        assert_eq!(mode(MSG_MISS, FRIEND, MOB), Some(164));
        assert_eq!(mode(MSG_STARTS_CASTING, FRIEND, MOB), Some(168));
        assert_eq!(mode(MSG_READIES, MOB, FRIEND), Some(177));
        assert_eq!(mode(SPORE_MSG, MOB, FRIEND), Some(174));
        assert_eq!(mode(MSG_SKILL_MISS, MOB, FRIEND), Some(181));
        assert_eq!(mode(MSG_MISS, MOB, FRIEND), Some(186));
        assert_eq!(mode(MSG_SKILL_DAMAGE, MOB, FRIEND), Some(185));
        assert_eq!(mode(MSG_HIT, MOB, FRIEND), Some(185));
        assert_eq!(
            mode(MSG_HIT, ALLY, MOB),
            Some(25),
            "party wins over alliance"
        );
        assert_eq!(mode(MSG_HIT, MOB, ALLY), Some(32));
    }

    #[test]
    fn npc_lines_take_the_observed_modes_and_relation() {
        let party = PartyRoster::default();
        let npc = kinds(EntityKind::Npc, EntityKind::Mob);
        let mode = |message, caster, target, kinds| {
            battle_log_mode(message, caster, target, ME, &party, kinds)
        };
        assert_eq!(mode(MSG_HIT, SOLDIER, MOB, npc), Some(40));
        assert_eq!(mode(MSG_SKILL_DAMAGE, MOB, SOLDIER, npc), Some(40));
        assert_eq!(mode(MSG_MISS, SOLDIER, MOB, npc), Some(41));
        assert_eq!(mode(MSG_READIES, MOB, SOLDIER, npc), Some(110));
        assert_eq!(mode(SPORE_MSG, MOB, SOLDIER, npc), Some(112));
        assert_eq!(mode(MSG_NO_EFFECT, MOB, SOLDIER, npc), Some(69));
        assert_eq!(
            mode(MSG_READIES, MOB, SOLDIER, ActorKinds::default()),
            None,
            "unknown kinds"
        );
        let mut lines = [ChatLine {
            channel: ChatChannel::Battle,
            ..Default::default()
        }];
        classify(&mut lines, MSG_HIT, SOLDIER, MOB, ME, &party, npc);
        assert_eq!(lines[0].relation, Some(ActorRelation::Npc));
        let mut readies = [ChatLine {
            channel: ChatChannel::Battle,
            ..Default::default()
        }];
        classify(&mut readies, MSG_READIES, MOB, SOLDIER, ME, &party, npc);
        assert_eq!(readies[0].relation, Some(ActorRelation::Npc));
        let mut own = [ChatLine {
            channel: ChatChannel::Battle,
            ..Default::default()
        }];
        classify(&mut own, MSG_READIES, ME, MOB, ME, &party, None);
        assert_eq!(own[0].relation, None, "own readies keep no relation");
    }

    #[test]
    fn a_character_on_either_side_keeps_the_line_out_of_the_npc_class() {
        let party = PartyRoster::default();
        let relation = |caster, target| third_party_relation(kinds(caster, target));
        assert_eq!(
            relation(EntityKind::Mob, EntityKind::Pc),
            Some(ActorRelation::MonsterOnOther)
        );
        assert_eq!(
            relation(EntityKind::Pc, EntityKind::Mob),
            Some(ActorRelation::OtherPc)
        );
        assert_eq!(
            relation(EntityKind::Pet, EntityKind::Npc),
            Some(ActorRelation::Npc)
        );
        assert_eq!(relation(EntityKind::Pet, EntityKind::Pc), None);
        assert_eq!(
            battle_log_mode(
                MSG_READIES,
                MOB,
                ALLY,
                ME,
                &party,
                kinds(EntityKind::Mob, EntityKind::Pc)
            ),
            Some(110),
            "a monster's readies line on another player takes mode 110"
        );
    }

    #[test]
    fn a_monster_skill_takes_the_mode_of_its_target() {
        let mut party = PartyRoster::default();
        party.set_party(ME, 0, true);
        party.set_party(FRIEND, 0, false);
        let mode = |message, target, kind| {
            let sides = kinds(EntityKind::Mob, kind);
            battle_log_mode(message, MOB, target, ME, &party, sides)
        };
        for (target, readies, status) in [(ME, 100, 102), (FRIEND, 105, 107), (ALLY, 110, 112)] {
            assert_eq!(mode(MSG_READIES, target, EntityKind::Pc), Some(readies));
            for message in MSG_SKILL_AFFLICTS {
                assert_eq!(
                    mode(message, target, EntityKind::Pc),
                    Some(status),
                    "{message}"
                );
            }
        }
        let gains = |target, kind| mode(MSG_SKILL_GAINS_EFFECT, target, kind);
        assert_eq!(gains(MOB, EntityKind::Mob), Some(111));
        assert_eq!(gains(ME, EntityKind::Pc), None);
    }

    #[test]
    fn a_monster_skill_damaging_another_player_takes_mode_40() {
        let party = PartyRoster::default();
        let sides = kinds(EntityKind::Mob, EntityKind::Pc);
        let mut lines = [ChatLine {
            channel: ChatChannel::Battle,
            ..Default::default()
        }];
        classify(&mut lines, MSG_SKILL_DAMAGE, MOB, FRIEND, ME, &party, sides);
        assert_eq!(
            lines[0].channel,
            ChatChannel::GameMessage { log_mode: Some(40) }
        );
        assert_eq!(lines[0].relation, Some(ActorRelation::MonsterOnOther));
    }

    #[test]
    fn a_monster_skill_and_its_first_status_are_one_entry() {
        let line = |text: &str| ChatLine {
            channel: ChatChannel::Battle,
            text: text.into(),
            ..Default::default()
        };
        let mut lines = vec![
            line("The Rock Lizard uses Sheep Song."),
            line("Trialkr is asleep."),
        ];
        let message = MSG_SKILL_AFFLICTS[1];
        let party = PartyRoster::default();
        let sides = kinds(EntityKind::Mob, EntityKind::Pc);
        classify(&mut lines, message, MOB, ME, ME, &party, sides);
        join_own_damage_entry(&mut lines, message);
        let texts: Vec<_> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(
            texts,
            ["The Rock Lizard uses Sheep Song.\nTrialkr is asleep."]
        );
    }

    #[test]
    fn resist_lines_take_their_target_modes_and_relations() {
        let roster = || {
            let mut party = PartyRoster::default();
            party.set_party(ME, 0, true);
            party.set_party(FRIEND, 0, false);
            party
        };
        let party = roster();
        let mode = |message, caster, target, kinds| {
            battle_log_mode(message, caster, target, ME, &party, kinds)
        };
        assert_eq!(
            mode(MSG_NO_EFFECT, MOB, ME, ActorKinds::default()),
            Some(59)
        );
        assert_eq!(
            mode(MSG_TARGET_NO_EFFECT, ME, ME, ActorKinds::default()),
            Some(59)
        );
        assert_eq!(
            mode(MSG_TARGET_NO_EFFECT, ALLY, ALLY, ActorKinds::default()),
            Some(69)
        );
        assert_eq!(
            mode(MSG_NO_EFFECT, MOB, FRIEND, ActorKinds::default()),
            Some(63)
        );
        assert_eq!(
            mode(MSG_NO_EFFECT, MOB, ALLY, ActorKinds::default()),
            Some(69)
        );
        assert_eq!(
            mode(
                MSG_NO_EFFECT,
                MOB,
                SOLDIER,
                kinds(EntityKind::Mob, EntityKind::Npc)
            ),
            Some(69)
        );
        let run = |message, caster, target, kinds| {
            let mut lines = [ChatLine {
                channel: ChatChannel::Battle,
                ..Default::default()
            }];
            classify(&mut lines, message, caster, target, ME, &party, kinds);
            let [line] = lines;
            line
        };
        let own_resist = run(MSG_NO_EFFECT, MOB, ME, ActorKinds::default());
        assert_eq!(
            own_resist.channel,
            ChatChannel::GameMessage { log_mode: Some(59) }
        );
        assert_eq!(own_resist.relation, None);
        let other_resist = run(
            MSG_NO_EFFECT,
            MOB,
            ALLY,
            kinds(EntityKind::Mob, EntityKind::Pc),
        );
        assert_eq!(
            other_resist.channel,
            ChatChannel::GameMessage { log_mode: Some(69) }
        );
        assert_eq!(other_resist.relation, Some(ActorRelation::MonsterOnOther));
        let npc_resist = run(
            MSG_NO_EFFECT,
            MOB,
            SOLDIER,
            kinds(EntityKind::Mob, EntityKind::Npc),
        );
        assert_eq!(npc_resist.relation, Some(ActorRelation::Npc));
        let monster_readies = run(
            MSG_READIES,
            MOB,
            ALLY,
            kinds(EntityKind::Mob, EntityKind::Pc),
        );
        assert_eq!(
            monster_readies.channel,
            ChatChannel::GameMessage {
                log_mode: Some(110)
            }
        );
        assert_eq!(
            monster_readies.relation,
            Some(ActorRelation::MonsterOnOther)
        );
        let monster_effect = run(SPORE_MSG, MOB, ALLY, kinds(EntityKind::Mob, EntityKind::Pc));
        assert_eq!(
            monster_effect.channel,
            ChatChannel::GameMessage {
                log_mode: Some(112)
            }
        );
        assert_eq!(monster_effect.relation, Some(ActorRelation::MonsterOnOther));
    }
}
