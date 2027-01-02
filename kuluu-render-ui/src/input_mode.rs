//! The `research/` and XIM citations in this file record history, not authority.
//! `docs/reference-citation-actors-camera-contracts.json` maps the audited ones to evidence or an open question.

use std::collections::VecDeque;

use bevy::prelude::Resource;
use ffxi_proto::assist_channel::AssistModeration;
use kuluu_render_core::snapshot::ChatArrivals;

#[derive(Resource, Debug, Clone, Default)]
pub enum InputMode {
    #[default]
    World,

    Chat(ChatBuffer),

    Menu(MenuStack),

    /// The trade pane is open and owns the keys. Its state lives in
    /// `hud::trade::TradeState`.
    Trade,

    Dialog(DialogCursor),

    /// The GM tell window owns input, at this choice row. The prompts live in
    /// `hud::gm_tell::GmTellQueue`.
    GmTell(usize),

    PassiveCursor(PassiveCursorState),

    /// Retail sub-target confirm step: an action was chosen from a menu and
    /// the flashing sub-target cursor is asking "on whom?". Esc returns to
    /// `return_to`; confirm fires the action at `candidate`.
    SubTarget(SubTargetState),

    /// The dedicated delivery box screen is open and modal. Focus/selector
    /// state lives in `hud::delivery::DeliveryScreenState`; this variant just
    /// suppresses world movement/camera and routes keys to the delivery handler.
    DeliveryBox,

    /// The /check window owns input: arrows move its equipment grid, confirm on
    /// View Wares opens the target's bazaar, Esc closes. Cursor state lives in
    /// `hud::check_view::CheckTarget`.
    Check,

    /// A browsed bazaar's wares list. Cursor/quantity state lives in
    /// `hud::bazaar_view::BazaarScreenState`; Esc leaves the bazaar (c2s 0x104)
    /// and returns to the Check window.
    Bazaar,

    /// The Auction House counter UI is open and modal. Screen/cursor state
    /// lives in `hud::auction::AuctionScreenState`; the native input layer
    /// drives it and emits the Ah* `AgentCommand`s.
    Auction,

    /// An NPC shop window is open and modal. Focus/cursor state lives in
    /// `hud::shop::ShopScreenState`; the shop itself has no close packet, so
    /// cancelling out of this mode is what ends it.
    Shop,
}

pub use crate::party_row_cursor::{PartyRowCursor, PartyRowList, ALLIANCE_ROWS, PARTY_ROWS};

/// The action pending behind a sub-target cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubTargetAction {
    Spell(u16),
    Ability(u16),
    WeaponSkill(u16),
    /// A monipulator's skill, by its monster skill id.
    MonsterSkill(u16),
    /// Ranged attack — targets an enemy, carries no id.
    Ranged,
    Item {
        container: u8,
        index: u8,
        item_no: u16,
    },
    /// "Switch Target": pick a different mob; confirm asks the server to move
    /// the battle target and it becomes the main target when the 0x058 lands.
    /// research/XiPackets/world/server/0x0058/README.md
    PickSub,
    /// A typed attack parks on the current enemy and keeps Commands visible.
    TypedAttack,
    /// The Commands list's Check row in a fight: the check is sent at the confirm
    /// and the list returns.
    Check,
    /// Root "Trade" with no current target: confirm makes the pick the target
    /// and opens the pane, or refuses out of range.
    Trade {
        return_root_cursor: usize,
    },
    /// A typed or macro line waits for its `<st>` token's pick. The line and
    /// the confirm belong to the text-token owner (`TextTokenPlugin`).
    HeldLine,
}

impl SubTargetAction {
    /// Whether confirming the cursor asks the server to move the battle target: the Switch Target
    /// row and a typed `/attack <st>`.
    pub fn switches_battle_target(self) -> bool {
        matches!(self, Self::PickSub | Self::TypedAttack)
    }
}

/// A provided catalogue suspends its page while the existing target picker owns input.
#[derive(Debug, Clone)]
pub struct ProviderTargetOrigin {
    pub selection: crate::menu_nav::MenuRowSelection,
    pub self_id: u32,
    pub zone_generation: u64,
    /// None preserves the existing action-specific confirmation return.
    pub confirm_to: Option<MenuStack>,
}

/// The Items list that an item use opened from the Items window returns to.
/// The reference shows that list again after the target confirm, with the
/// target kept (docs/items-window-observations.md). The origin belongs to one
/// character in one zone; after a zone change or logout the confirm goes to the world.
#[derive(Debug, Clone)]
pub struct ItemListOrigin {
    /// The menu stack with the Items list level on top.
    pub list: MenuStack,
    pub self_id: u32,
    pub zone_generation: u64,
}

impl ItemListOrigin {
    pub fn new(list: MenuStack, snapshot: &kuluu_snapshot::SceneSnapshot) -> Option<Box<Self>> {
        Some(Box::new(Self {
            list,
            self_id: snapshot.self_char_id?,
            zone_generation: snapshot.zone_generation,
        }))
    }

    /// Whether the character and zone that opened the list are still current.
    pub fn is_current(&self, snapshot: &kuluu_snapshot::SceneSnapshot) -> bool {
        snapshot.stage == kuluu_snapshot::Stage::InZone
            && snapshot.self_char_id == Some(self.self_id)
            && snapshot.zone_generation == self.zone_generation
    }
}

/// Where a ground-target spell will land, in wire yalms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundPoint {
    /// The sub-target the point started from. Another one discards the point.
    pub seed: u32,
    pub at: kuluu_snapshot::Vec3,
    /// The floor height under the seed actor less its server height, in wire z.
    /// The reference's sent height agrees with an offset from the actor on the floor
    /// (docs/ground-target-confirm-observations-20261222.json).
    pub origin_lift: f32,
}

impl GroundPoint {
    /// The point of `state` while it still belongs to the cursor's candidate.
    pub fn of(state: &SubTargetState) -> Option<Self> {
        state.ground.filter(|p| Some(p.seed) == state.candidate)
    }
}

/// The range a pending command puts on its sub-target cursor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CommandRange {
    pub yalms: f32,
    /// Spells, weapon skills and abilities measure along the ground only.
    pub uses_height: bool,
}

impl CommandRange {
    /// The range of a spell or command record's code, as the table holds it.
    pub fn of_record_code(code: u8) -> Option<Self> {
        ffxi_dat::command_range::range_code_yalms(code).map(|yalms| Self {
            yalms: f32::from(yalms),
            uses_height: false,
        })
    }
}

/// The range `/attack` puts on its sub-target cursor
/// (docs/sub-target-range-colour-research-implement-d433-w345-20261228.md).
pub const ATTACK_COMMAND_RANGE: CommandRange = CommandRange {
    yalms: 30.0,
    uses_height: true,
};
/// Any command range reads out of range from here on.
const REACH_CEILING: f32 = 25.0;
/// Half-width of the band at the range.
const REACH_BAND: f32 = 0.5;
/// Yalms in one unit of an actor's radius byte.
const RADIUS_UNIT_YALMS: f32 = 0.1;

/// What a range test reads between the player and the sub-target, in yalms.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CommandSpan {
    /// Distance along the ground.
    pub flat: f32,
    /// Distance in three dimensions.
    pub full: f32,
    /// Both actors' radii together.
    pub radii: f32,
}

impl CommandSpan {
    /// A span between two actors at one height.
    pub fn level(distance: f32, radii: f32) -> Self {
        Self {
            flat: distance,
            full: distance,
            radii,
        }
    }

    /// Both radii in yalms, from the server's radius bytes. An actor whose
    /// byte has not arrived has none.
    pub fn radii_of(snapshot: &kuluu_snapshot::SceneSnapshot, a: u32, b: u32) -> f32 {
        let tenths = |id| u16::from(snapshot.model_radii.get(&id).copied().unwrap_or(0));
        f32::from(tenths(a) + tenths(b)) * RADIUS_UNIT_YALMS
    }
}

/// How a sub-target stands against the range of the pending command. The world
/// arrow and the party row marker share this one rule
/// (docs/sub-target-range-colour-research-implement-d433-w345-20261228.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CommandReach {
    #[default]
    Within,
    AtLimit,
    Beyond,
}

impl CommandReach {
    /// The band takes the distance less both radii; the ceiling takes the
    /// distance as it is.
    pub fn of(span: CommandSpan, range: CommandRange) -> Self {
        let distance = if range.uses_height {
            span.full
        } else {
            span.flat
        };
        let reach = distance - span.radii;
        if reach > range.yalms + REACH_BAND || distance >= REACH_CEILING {
            Self::Beyond
        } else if reach > range.yalms - REACH_BAND {
            Self::AtLimit
        } else {
            Self::Within
        }
    }
}

#[derive(Debug, Clone)]
pub struct SubTargetState {
    pub provider_origin: Option<ProviderTargetOrigin>,
    /// Set when the Items window opened this pick; see [`ItemListOrigin`].
    pub item_origin: Option<Box<ItemListOrigin>>,
    pub action: SubTargetAction,

    /// TARGETTYPE bitmask for the pending action (ffxi-proto valid_target).
    pub flags: u16,
    pub candidate_filter: Option<u16>,

    /// A typed `/ma ... <st>` line opened this pick. Up and Down walk the
    /// party list, Left and Right every nearby entity, and Tab the world ring
    /// without the caster.
    pub typed_spell: bool,

    /// Entity currently under the sub-target cursor. None when no valid
    /// candidate exists in range (cursor parks on self only if SELF is valid).
    pub candidate: Option<u32>,

    /// Set for `<stpt>` and `<stal>`: the cursor walks the party rows and
    /// `candidate` stays `None`, so nothing in the world is marked.
    pub party: Option<PartyRowCursor>,

    /// The pending spell lands on the ground, so Ctrl or Alt with an arrow moves its
    /// point instead of the camera. Set by the selection plugin once the cursor is up.
    pub ground_spell: bool,

    /// The ground point of a ground-target spell, once a move key set it.
    pub ground: Option<GroundPoint>,

    /// Mode to restore on Esc (retail: back to the menu, cursor preserved).
    pub return_to: Box<InputMode>,

    /// "Switch Target" confirm sent a c2s ChangeTarget for this candidate: the
    /// picker holds until the server's 0x058 commits it into the main target
    /// (or the wait lapses), so the target frame only swaps on the server's
    /// word. Cycling to another candidate cancels the wait.
    /// research/XiPackets/world/server/0x0058/README.md
    pub pending_switch: Option<u32>,

    /// When `pending_switch` was armed; the wait lapses if no 0x058 lands.
    /// research/XiPackets/world/server/0x0058/README.md
    pub pending_since: Option<bevy::platform::time::Instant>,

    /// The range of the pending command, where it is known. A held line sets it
    /// at opening; the selection plugin sets it for a spell, ability or weapon
    /// skill once the cursor is up.
    pub pick_range: Option<CommandRange>,
}

impl InputMode {
    /// The mode a closed chat line returns to: the choice menu it opened over,
    /// or the world.
    pub fn after_chat(dialog_return: Option<Box<DialogCursor>>) -> Self {
        dialog_return.map_or(InputMode::World, |cursor| InputMode::Dialog(*cursor))
    }

    /// Whether what is on screen reads the arrow keys, so they must not turn or tilt the camera.
    /// The match has no wildcard, so a new mode has to answer here. The paired observation covers
    /// the shop's count and confirm boxes; the other windows follow from reading the arrows.
    pub fn takes_arrow_keys(&self) -> bool {
        match self {
            // The reference turns the camera with Left and Right under a ground-target cursor
            // (docs/area-cursor-paired-observations-20261222.json). Whether it does under the
            // other target cursors is unobserved.
            Self::World | Self::SubTarget(_) => false,
            Self::Chat(_)
            | Self::Menu(_)
            | Self::Trade
            | Self::Dialog(_)
            | Self::GmTell(_)
            | Self::PassiveCursor(_)
            | Self::DeliveryBox
            | Self::Check
            | Self::Bazaar
            | Self::Auction
            | Self::Shop => true,
        }
    }

    /// Whether the player is at rest: in the world, or at the Commands list that a fight keeps
    /// open, with no page over it and the keys on it. A window that opens only from the world, and
    /// a world control that needs no world target, are free in both.
    pub fn at_base(&self) -> bool {
        match self {
            Self::World => true,
            Self::Menu(stack) => stack.is_engaged_list() && stack.log_focus.is_none(),
            _ => false,
        }
    }

    /// The event frame cursor that is on screen: the dialog cursor itself, or
    /// the one a chat line opened over an event choice menu keeps.
    pub fn dialog_cursor(&self) -> Option<&DialogCursor> {
        match self {
            InputMode::Dialog(cursor) => Some(cursor),
            InputMode::Chat(buf) => buf.dialog_return.as_deref(),
            _ => None,
        }
    }

    /// The full-log cursor state that is on screen. It is the passive cursor
    /// itself, or the one a `/tell` line opened from the Link menu sits over.
    pub fn passive_cursor(&self) -> Option<&PassiveCursorState> {
        match self {
            InputMode::PassiveCursor(s) => Some(s),
            InputMode::Chat(buf) => buf.under_link_menu.as_ref(),
            InputMode::Menu(stack) => stack.log_focus.as_deref(),
            _ => None,
        }
    }

    /// The Abilities category page the reference keeps drawn, unfocused,
    /// while a Pet Command or a monster skill waits for its target. A Job Abil.
    /// or spell target step draws no menu window, so every other list returns
    /// `None`. See
    /// `docs/abilities-target-step-category-observation-implement-e684-w40-20261215.md`
    /// and `docs/event-work-monstrosity-landed-check-implement-084c-w437-20261225.json`.
    pub fn ability_target_parent(&self) -> Option<MenuStack> {
        use crate::menu_nav::AbilityCategory;
        use crate::menu_nav::MenuRoute;
        let Self::SubTarget(state) = self else {
            return None;
        };
        let origin = state.provider_origin.as_ref()?;
        if origin.selection.projection.route != MenuRoute::Abilities {
            return None;
        }
        let Self::Menu(list) = &*state.return_to else {
            return None;
        };
        let list_of = |category: AbilityCategory| MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: category.page(),
        };
        let kind = list.current()?.kind;
        // A monipulator's Monster Skills take the weapon skill page.
        let monster_skill = matches!(state.action, SubTargetAction::MonsterSkill(_))
            && kind == list_of(AbilityCategory::Weapon);
        if kind != list_of(AbilityCategory::Pet) && !monster_skill {
            return None;
        }
        let mut parent = list.clone();
        parent.pop().then_some(parent)
    }

    /// [`MenuStack::window_monipulator`] for the menu on screen, else `live`.
    pub fn window_monipulator(&self, kind: MenuKind, live: bool) -> bool {
        match self.menu_presentation() {
            Self::Menu(stack) => stack.window_monipulator(kind, live),
            _ => live,
        }
    }

    /// The mode whose windows are on screen. The menu that Switch Target or a typed `/attack <st>`
    /// was chosen over stays drawn under the target cursor
    /// (docs/solo-combat-paired-observations-survey-b64a-w35-20261227.json).
    pub fn menu_presentation(&self) -> &Self {
        match self {
            Self::SubTarget(state) if state.action.switches_battle_target() => &state.return_to,
            Self::Chat(buffer) if buffer.under_menu.is_some() => {
                buffer.under_menu.as_deref().unwrap_or(self)
            }
            mode => mode,
        }
    }

    /// Whether the Equipment window is open, alone or under a chat line.
    pub fn equipment_window_open(&self) -> bool {
        matches!(self.menu_presentation(), InputMode::Menu(stack)
            if stack.levels.iter().any(|level| level.kind == MenuKind::Equipment))
    }

    /// Whether a chat line is up over the Items window or the Status screen.
    /// The reference then blanks the top bar and draws no cursor on them.
    /// The Equipment window under a line is unobserved.
    pub fn items_or_status_under_chat(&self) -> bool {
        let Self::Chat(buffer) = self else {
            return false;
        };
        matches!(buffer.under_menu.as_deref(), Some(Self::Menu(stack))
        if matches!(
            stack.current().map(|level| level.kind),
            Some(MenuKind::Items | MenuKind::Status)
        ))
    }
}

impl SubTargetState {
    pub fn open(action: SubTargetAction, flags: u16, return_to: InputMode) -> Self {
        Self {
            action,
            provider_origin: None,
            item_origin: None,
            flags,
            candidate_filter: None,
            typed_spell: false,
            candidate: None,
            party: None,
            ground_spell: false,
            ground: None,
            return_to: Box::new(return_to),
            pending_switch: None,
            pending_since: None,
            pick_range: None,
        }
    }

    /// The range the pending command puts on the cursor, where it is known.
    pub fn command_range(&self) -> Option<CommandRange> {
        match self.action {
            SubTargetAction::TypedAttack => Some(ATTACK_COMMAND_RANGE),
            _ => self.pick_range,
        }
    }
}

pub const DIALOG_MAX_CHOICE: u32 = 7;

/// The pages of an event's zone window: the first page, of regions or of every zone, and the
/// zone page of the region opened from it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AreaPickCursor {
    pub regions: crate::menu_nav::ListFocus,
    /// The open region's index in the Search area table and its zone page.
    pub open: Option<(usize, crate::menu_nav::ListFocus)>,
}

/// The filter box beside an event's list window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ListCursor {
    /// The filter row the list shows.
    pub filter: usize,
    /// Whether the filter box owns the keys, with its cursor on `filter_cursor`.
    pub in_filter: bool,
    pub filter_cursor: usize,
}

#[derive(Debug, Clone, Default)]
pub struct DialogCursor {
    pub cursor: u32,
    /// Line buffer for a free-text dialog frame (`DialogState::text_entry`,
    /// e.g. the delivery-box recipient prompt). `None` for choice/speech
    /// frames; initialized when the text-entry frame is first handled.
    pub entry: Option<String>,
    /// The language filter of an event's list window.
    pub list: ListCursor,
    /// The page and cursor of an event's zone window.
    pub area: AreaPickCursor,
    /// Commands parent retained while its asynchronous Mog House dialog owns input.
    pub mog_house_origin: Option<MogHouseMenuOrigin>,
}

#[derive(Debug, Clone)]
pub struct MogHouseMenuOrigin {
    pub parent: Box<MenuStack>,
    pub self_char_id: Option<u32>,
    pub zone_generation: u64,
    /// False until the session supplies the opening frame; absence before then is not a close.
    pub opened: bool,
}

/// Editor provenance qualifies optional post-submit handoffs; ordinary constructors default to Unknown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ChatOrigin {
    #[default]
    Unknown,
    World,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ChatComposeChannel {
    #[default]
    Say,
    Party,
    Linkshell1,
    Linkshell2,
    Unity,
    Shout,
    /// Plain lines go to the Tell mode's name, which the client host holds.
    Tell,
}

impl ChatComposeChannel {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Say => "Say",
            Self::Party => "Party",
            Self::Linkshell1 => "Linkshell 1",
            Self::Linkshell2 => "Linkshell 2",
            Self::Unity => "Unity",
            Self::Shout => "Shout",
            Self::Tell => "Tell",
        }
    }
    pub const fn command_prefix(self) -> &'static str {
        match self {
            Self::Say => "/say ",
            Self::Party => "/party ",
            Self::Linkshell1 => "/linkshell ",
            Self::Linkshell2 => "/linkshell2 ",
            Self::Unity => "/unity ",
            Self::Shout => "/shout ",
            Self::Tell => "/tell ",
        }
    }
}

/// The existing chat editor owns this session-only default.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct DefaultChatMode(pub ChatComposeChannel);

#[derive(Debug, Clone)]
pub struct CommandsChatReturn {
    pub source: crate::menu_nav::MenuProjectionKey,
    pub stack: MenuStack,
    pub entry: WorldCommandsEntry,
    pub selection: crate::menu_nav::MenuRowSelection,
}

/// The longest draft a chat line keeps, counted in Unicode scalar values.
///
/// The reference baseline keeps the first 120 typed ASCII characters of a
/// draft and drops later ones without moving the caret. The unit for wider
/// characters, paste and command prefixes is unverified. The insertion path
/// owns the limit, so every inserted character shares it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatLineLimit(usize);

impl ChatLineLimit {
    /// The reference baseline's draft limit, in Unicode scalar values.
    pub const REFERENCE: Self = Self(120);

    pub const fn max_chars(self) -> usize {
        self.0
    }

    /// Characters that still fit after `text` is in the buffer.
    pub fn remaining(self, text: &str) -> usize {
        self.0.saturating_sub(text.chars().count())
    }
}

impl Default for ChatLineLimit {
    fn default() -> Self {
        Self::REFERENCE
    }
}

/// The active draft limit. One insertion owner reads it.
pub const CHAT_LINE_LIMIT: ChatLineLimit = ChatLineLimit::REFERENCE;

#[derive(Debug, Clone, Default)]
pub struct ChatBuffer {
    pub text: String,
    pub channel: Option<ChatComposeChannel>,
    pub commands_return: Option<CommandsChatReturn>,
    /// Only the chat owner stamps a deferred transfer. New editors must omit this token.
    pub key_transfer: Option<u64>,
    /// The opener supplies this witness; submission cannot infer it from its return mode.
    pub origin: ChatOrigin,

    /// The full log and Link menu that stay on screen under this line. Tell
    /// from the Link menu sets it; the reference keeps both beneath the line.
    pub under_link_menu: Option<PassiveCursorState>,

    /// The menu that stays drawn, unfocused, under this line, and that the
    /// keys return to when the line closes, as over the Equipment window.
    pub under_menu: Option<Box<InputMode>>,

    /// The line answers a question instead of holding chat. Its text goes to
    /// the asker and not to the chat channel or the history.
    pub prompt: Option<ChatPrompt>,

    /// The sub-target cursor that stays up under this line. Typing a slash line
    /// does not close it; closing the line returns to it.
    pub under_sub_target: Option<Box<SubTargetState>>,

    /// The event choice menu cursor that stays on screen under this line. The
    /// line opened over the menu, and closing it returns to that cursor row.
    pub dialog_return: Option<Box<DialogCursor>>,

    /// A chord's letter key. The editor drops its first press so the chord that
    /// opened the line does not also type its letter.
    pub swallow_key: Option<bevy::input::keyboard::KeyCode>,

    /// UTF-8 byte offset of the insertion point.
    cursor: usize,

    /// Text an input method is still composing at the caret. It is drawn in the
    /// line and is not part of the draft, so it is never sent.
    pub composition: String,

    /// How far back in [`ChatHistory`] Up/Down has paged. `None` is the fresh
    /// line being typed; `Some(0)` is the most recent submission.
    pub history_pos: Option<usize>,

    /// The line that was being typed when paging into history started, restored
    /// when Down walks back past the newest entry.
    pub draft: Option<String>,
}

/// A question the chat line can ask in place of its channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatPrompt {
    /// Send Message: the friend the PlayOnline message goes to.
    FriendName,
}

impl ChatPrompt {
    pub fn label(self) -> &'static str {
        match self {
            Self::FriendName => "Friend's Name:",
        }
    }
}

impl ChatBuffer {
    pub fn from_world() -> Self {
        Self {
            origin: ChatOrigin::World,
            ..Self::default()
        }
    }

    pub fn empty() -> Self {
        Self::default()
    }

    pub fn with_prefix(prefix: &str) -> Self {
        Self {
            text: prefix.to_string(),
            cursor: prefix.len(),
            ..Self::default()
        }
    }

    pub fn cursor(&self) -> usize {
        let mut cursor = self.cursor.min(self.text.len());
        while !self.text.is_char_boundary(cursor) {
            cursor -= 1;
        }
        cursor
    }

    pub fn move_left(&mut self) {
        let cursor = self.cursor();
        self.cursor = cursor - ffxi_proto::text::last_unit_len(&self.text[..cursor]);
    }

    pub fn move_right(&mut self) {
        let cursor = self.cursor();
        self.cursor = cursor + ffxi_proto::text::first_unit_len(&self.text[cursor..]);
    }

    pub fn move_home(&mut self) {
        self.cursor = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor = self.text.len();
    }

    pub fn insert_text(&mut self, text: &str) {
        let mut remaining = CHAT_LINE_LIMIT.remaining(&self.text);
        for c in text.chars().filter(|c| !c.is_control()) {
            if remaining == 0 {
                break;
            }
            let cursor = self.cursor();
            self.text.insert(cursor, c);
            self.cursor = cursor + c.len_utf8();
            remaining -= 1;
        }
    }

    /// Inserts committed input-method text, from
    /// [`ffxi_proto::text::compose_ime`], whole or not at all. The reference
    /// counts the line in bytes, both as stored and with its phrases written
    /// out (retail FFXiMain 30261102_0, f_101ad220).
    pub fn insert_composed(&mut self, draft: &str) -> bool {
        let added = ffxi_proto::text::encode(draft).len();
        let stored = ffxi_proto::text::encode(&self.text).len();
        let written = ffxi_proto::text::written_len(&self.text);
        if stored.max(written) + added > CHAT_LINE_LIMIT.max_chars() {
            return false;
        }
        let cursor = self.cursor();
        self.text.insert_str(cursor, draft);
        self.cursor = cursor + draft.len();
        true
    }

    /// Removes and returns the run of non-space characters before the cursor.
    pub fn take_word_before_cursor(&mut self) -> String {
        let end = self.cursor();
        let start = self.text[..end]
            .char_indices()
            .rev()
            .take_while(|(_, c)| {
                !c.is_whitespace()
                    && !ffxi_proto::text::is_raw_byte(*c)
                    && ffxi_proto::autotranslate::draft_token_tag(*c).is_none()
            })
            .last()
            .map_or(end, |(index, _)| index);
        self.cursor = start;
        self.text.drain(start..end).collect()
    }

    /// Right after a phrase token the whole phrase turns into plain text and
    /// loses its last character, as the reference editor does.
    pub fn backspace(&mut self) {
        let end = self.cursor();
        let phrase = self.text[..end]
            .chars()
            .next_back()
            .and_then(|c| ffxi_proto::autotranslate::draft_token_text(c).map(|text| (c, text)));
        if let Some((token, mut phrase)) = phrase {
            phrase.pop();
            let start = end - token.len_utf8();
            self.text.replace_range(start..end, &phrase);
            self.cursor = start + phrase.len();
            return;
        }
        self.move_left();
        let start = self.cursor();
        self.text.drain(start..end);
    }

    pub fn delete(&mut self) {
        self.cursor = self.cursor();
        let end = self.cursor + ffxi_proto::text::first_unit_len(&self.text[self.cursor..]);
        self.text.drain(self.cursor..end);
    }

    /// Page one entry further back. No-op at the oldest entry or on an empty
    /// history.
    pub fn recall_older(&mut self, history: &ChatHistory) {
        let next = match self.history_pos {
            None => 0,
            Some(pos) => pos + 1,
        };
        let Some(entry) = history.get(next) else {
            return;
        };
        if self.history_pos.is_none() {
            self.draft = Some(std::mem::take(&mut self.text));
        }
        self.text = entry.to_string();
        self.move_end();
        self.history_pos = Some(next);
    }

    /// Page one entry forward, landing back on the stashed draft past the
    /// newest entry. No-op when not paging.
    pub fn recall_newer(&mut self, history: &ChatHistory) {
        let Some(pos) = self.history_pos else {
            return;
        };
        match pos
            .checked_sub(1)
            .and_then(|next| history.get(next).map(|entry| (next, entry.to_string())))
        {
            Some((next, entry)) => {
                self.text = entry;
                self.history_pos = Some(next);
            }
            None => {
                self.text = self.draft.take().unwrap_or_default();
                self.history_pos = None;
            }
        }
        self.move_end();
    }
}

/// Lines the player has submitted from the chat bar, newest first. Kept as a
/// resource so it outlives the per-open [`ChatBuffer`].
#[derive(Resource, Debug, Clone, Default)]
pub struct ChatHistory {
    entries: VecDeque<String>,
}

/// Retail's text input recalls a bounded number of past lines rather than the
/// whole session; 32 covers a fight's worth of commands without unbounded growth.
pub const CHAT_HISTORY_MAX: usize = 32;

impl ChatHistory {
    /// `index` 0 is the most recent submission.
    pub fn get(&self, index: usize) -> Option<&str> {
        self.entries.get(index).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Records a submitted line. Blank lines and an immediate repeat of the
    /// newest entry are dropped so paging stays useful when a command is spammed.
    pub fn push(&mut self, line: &str) {
        if line.trim().is_empty() || self.entries.front().is_some_and(|prev| prev == line) {
            return;
        }
        self.entries.push_front(line.to_string());
        self.entries.truncate(CHAT_HISTORY_MAX);
    }
}

/// A root-menu row that ends the session. Each has its own Yes/No prompt.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum SessionExit {
    LogOut,
    ShutDown,
}

impl SessionExit {
    /// The question the reference prompt shows, recorded for both rows.
    pub fn question(self) -> &'static str {
        match self {
            Self::LogOut => "Log out?",
            Self::ShutDown => "Shut down?",
        }
    }
}

/// Which question of [`MenuKind::ItemDropQuestion`] is open. A linkshell
/// answers all three, another protected item the first.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum ItemDropStep {
    Protected,
    ShellUnrecycled,
    ShellDisbanded,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum MenuKind {
    Root,

    /// Yes/No prompt over the retained root menu, cursor defaulting to No.
    /// Only Yes starts the exit; No and Escape return to the root unchanged.
    SessionExitConfirm {
        exit: SessionExit,
    },

    Provided {
        route: crate::menu_nav::MenuRoute,
        page: crate::menu_nav::MenuPageId,
    },

    Config,

    /// A Config page opened from its category row. The categories stay drawn
    /// beside it as a read-only backdrop.
    ConfigPage(crate::config_ids::ConfigPageId),

    /// A submenu that replaces the Config category list (Windows, Log,
    /// Font Colors), drawn as a list under the "Config" title.
    ConfigSubmenu(crate::config_ids::ConfigSubmenuId),

    /// A list page opened from a Config submenu row; its window keeps the
    /// submenu drawn beside it.
    ConfigList(crate::config_ids::ConfigListId),

    Controls,

    Debug,

    Graphics,

    /// DLSS Config submenu pushed from the Graphics list's "DLSS Config" row:
    /// the quality tier plus the Neural Uplift block
    /// (graphics_settings::DLSS_CONFIG_SECTIONS).
    GraphicsDlss,

    Magic,

    Abilities,

    Items,

    /// Key Items category page (Temporary, Permanent, ... from the install's
    /// key-item table); each row opens [`MenuKind::KeyItems`] for its section.
    KeyItemCategories,

    /// Owned key items of one category (`section` indexes the table's
    /// sections). `None` lists every owned key item: the fallback when the
    /// install's table has no sections.
    KeyItems {
        section: Option<u8>,
    },

    /// Retail Command Menu "Items": only items that can actually be used
    /// right now (LSB 0x037 semantics — see `hud::menu::item_usable_now`),
    /// each row firing Use directly instead of opening the full bag.
    UsableItems,

    /// Per-item context menu pushed from the Items window (retail's item
    /// submenu): Use / Take Out / Put in <bag> rows for the focused slot.
    ItemAction {
        container: u8,
        index: u8,
        item_no: u16,
    },

    /// The Treasure Pool window, opened from the target command menu's
    /// Treasure row. Drawn by the item window in its pool mode.
    TreasurePool,

    /// Cast Lot / Pass for one pool slot. `item_no` is the item the row
    /// showed; the decision is dropped if the slot now holds another item.
    TreasureAction {
        slot: u8,
        item_no: u16,
    },

    /// Yes/No step under the Item submenu's Drop row, cursor defaulting to No.
    /// Confirming sends c2s 0x028 ITEM_DUMP for the whole stack.
    /// vendor/server/src/map/packets/c2s/0x028_item_dump.cpp
    ItemDropConfirm {
        container: u8,
        index: u8,
        item_no: u16,
        quantity: u32,
    },

    /// A further Yes/No question before a protected item is dropped, cursor
    /// defaulting to No. It stands over the Item submenu and replaces
    /// [`MenuKind::ItemDropConfirm`].
    ItemDropQuestion {
        container: u8,
        index: u8,
        item_no: u16,
        step: ItemDropStep,
    },

    /// The amount selector opened by Enter on a stacked Recycle Bin row; the
    /// level cursor is the amount minus one. Confirming moves that amount to
    /// the inventory.
    ItemRetrieve {
        index: u8,
        item_no: u16,
        quantity: u32,
    },

    /// Yes/No step pushed from a Key Items row: "Examine <name>?", cursor on
    /// Yes. Yes replaces it with [`MenuKind::KeyItemDetail`] (kuluu-next-zdd.3).
    KeyItemExamine {
        id: u16,
    },

    /// Read-only key-item detail pane: bullet + name, then the description
    /// lines. Escape returns to the Key Items list with its cursor kept.
    KeyItemDetail {
        id: u16,
    },

    Equipment,

    /// The Master / Automaton choice a Puppetmaster's Equipment opens first. The
    /// `AutomatonEquipmentMenuPlugin` inserts it; other jobs go straight to `Equipment`.
    EquipmentChoice,

    /// The automaton equipment screen; its cursor lives in
    /// `hud::automaton_equipment::AutomatonScreen`.
    Automaton,
    /// The Maze tabula picker, over the Items list. `MazeMongerPlugin` owns it.
    MazeTabula,

    /// The Blue Magic Set Spells editor, pushed over the Blue Magic Options page. Its
    /// cursor and data live in `hud::blue_spell_editor::BlueSpellView`.
    BlueSpells,

    Status,

    EquipSlot(u8),
    EquipInventory,
    EquipmentStorage,

    Communication,

    /// Communication > Friend List: To List, Messages and Online Stat.
    FriendList,

    /// The Blacklist window (reference `blklist`), opened by `/blacklist`.
    Blacklist,

    /// Its Options side menu (`blkmain`): one row, Delete.
    BlacklistOptions,

    /// One Friend List view. The Friend List rows stay drawn at its right.
    FriendView(crate::menu_nav::FriendView),

    /// Party submenu (reference prty1): the observed rows and help; actions
    /// stay unavailable until specified (kuluu-next-yxy).
    /// The Party submenu. The role fixes its rows; a role change closes it,
    /// except a change between the two leader roles, which keeps its row.
    Party(crate::menu_nav::PartyRole),

    /// The leader's treasure method list, opened from the Party rows.
    PartyDistribution,

    /// The Form and Dissolve rows, opened from the leader's Alliance row.
    PartyAlliance,
    /// The Yes and No rows that the Party row opens while an invitation is
    /// pending, in place of the Party rows.
    PartyInvitation,
    /// The party invitation alert sound list.
    PartyAlarmType,
    /// The party search language list.
    PartyLanguages,

    /// Player Search criteria menu (reference searchma): observed rows and
    /// help; queries stay unavailable until specified.
    Search,

    /// Original Config categories (reference configwi, kuluu-next-rmo.1);
    /// Advanced opens the native settings page (`Config`).
    ConfigCategories,

    /// Status > Currencies (page 1) or Currencies 2 (page 2), reference
    /// `evitem` (kuluu-next-zdd.9.2). Drawn by `hud::currencies`.
    Currencies {
        page: u8,
    },

    /// Macros submenu (reference mcrmenu): Edit Macro, Edit Equip. Set.
    Macros,

    /// Macro book list (mcrselec), 20 books per page.
    MacroBooks {
        page: u8,
    },

    /// Options for one zero-based macro book (mcrselop).
    MacroBookOptions {
        book: u8,
    },

    /// Yes/No question on a macro book before Paste or Delete; the cursor is
    /// 0 Yes, 1 No (survey-8409-c r77, r87).
    MacroBookConfirm {
        book: u8,
        ask: crate::menu_nav::MacroBookAsk,
    },

    /// Yes/No question on the whole macro set of the grid under it, before Paste
    /// or Delete; the cursor is 0 Yes, 1 No.
    MacroSetConfirm {
        book: u8,
        set: u8,
        ask: crate::menu_nav::MacroBookAsk,
    },

    /// Macro editor grid (mcr1edlo/mcr2edlo) for a zero-based book and set;
    /// the cursor is the slot, Ctrl1-0 then Alt1-0 (kuluu-next-zdd.8.2).
    MacroEditor {
        book: u8,
        set: u8,
    },

    /// Macro edit window (`macro`) for one slot of a book's set; the cursor
    /// is the field: Prev, Next, Name, Lines 1-6 (kuluu-next-zdd.8.3).
    MacroEdit {
        book: u8,
        set: u8,
        slot: u8,
    },

    /// Equipment set list (mcres20), 20 sets per page.
    EquipSets {
        page: u8,
    },

    /// Options for one zero-based equipment set (mcresmn), beside the list.
    EquipSetOptions {
        set: u8,
    },

    /// Slot grid of one equipment set (mcresed); the cursor is the
    /// equipment index of the selected slot.
    EquipSetEdit {
        set: u8,
    },

    /// Piece list for one slot of a set: Remove, Keep, then the items
    /// that fit. The cursor is the row.
    EquipSetPiece {
        set: u8,
        slot: u8,
    },

    /// Container list behind the piece list's Storage Options row; the
    /// cursor is the row.
    EquipSetStorage {
        set: u8,
        slot: u8,
    },

    /// Yes/No question that replaces Options before it changes a set;
    /// the cursor is 0 Yes, 1 No.
    EquipSetConfirm {
        set: u8,
        ask: crate::menu_nav::EquipSetAsk,
    },

    /// Browsable canned-emote list under Communication; rows come from the
    /// scraped LSB emote table, Job gated on the s2c 0x11A bits.
    EmoteList,

    /// Full-screen Map screen rendered by `hud::map_screen`: a full-screen map
    /// with a top-right command submenu (Markers / Wide Scan / Change Map). The
    /// stack only carries this level; the submode + cursor live in the bespoke
    /// `hud::map_screen::MapScreenState`, so the generic menu is suppressed while
    /// it is on top.
    Map,
}

#[derive(Debug, Clone)]
pub struct MenuLevel {
    pub kind: MenuKind,
    pub cursor: usize,
}

/// Retail's Command Menu draws two columns: the left holds the parent level
/// (the Root command list at depth 1), the right the current/top level (a
/// preview of the highlighted category at depth 1). `active_pane` says which
/// column the cursor keys drive.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Default)]
pub enum Pane {
    Left,
    #[default]
    Right,
}

/// An inventory instance selected before its destination equipment slot.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct EquipmentItemChoice {
    pub reference: kuluu_snapshot::EquippedRef,
    pub item_no: u16,
}

impl EquipmentItemChoice {
    pub fn is_current(self, snapshot: &kuluu_snapshot::SceneSnapshot) -> bool {
        snapshot
            .container(self.reference.container)
            .is_some_and(|bag| {
                bag.items.iter().any(|item| {
                    item.index == self.reference.container_index && item.item_no == self.item_no
                })
            })
    }

    /// Prefer the exact equipped instance; otherwise use the first compatible slot.
    pub fn initial_slot(self, snapshot: &kuluu_snapshot::SceneSnapshot) -> Option<u8> {
        if !self.is_current(snapshot) {
            return None;
        }
        snapshot
            .equipped_refs
            .iter()
            .enumerate()
            .find_map(|(slot, reference)| {
                (*reference == Some(self.reference)
                    && snapshot.equipped[slot] == Some(self.item_no))
                .then_some(slot)
            })
            .map(|slot| slot as u8)
            .or_else(|| {
                let mask = ffxi_vocab::equip_info::lookup(self.item_no)?.slot_mask;
                (mask != 0).then(|| mask.trailing_zeros() as u8)
            })
    }
}

impl MenuKind {
    pub fn is_equipment_items(self) -> bool {
        matches!(self, Self::EquipSlot(_) | Self::EquipInventory)
    }
}

#[derive(Debug, Clone, Default)]
pub struct MenuStack {
    /// What the quick Commands list was opened on. Only a stack that starts at
    /// the Commands page has it.
    pub commands: Option<crate::commands_context::CommandsContext>,
    pub world_commands_caller: Option<WorldCommandsCaller>,
    pub levels: Vec<MenuLevel>,
    /// Depth and kind of each level that Right opened beside its parent list.
    /// The kind makes a mark void when other code replaces that level.
    side_levels: Vec<(usize, MenuKind)>,
    /// Depth, kind and monster variant of each level as it opened. See
    /// [`MenuStack::latch_monipulator`].
    window_variants: Vec<(usize, MenuKind, bool)>,
    pub active_pane: Pane,
    pub equipment_container: u8,
    /// Item-list row remembered until Equipment closes.
    pub equipment_cursor: usize,
    /// Logical viewport shared by Equipment input, preview, and filtered lists.
    pub equipment_viewport: crate::list_cursor::ListViewport,
    /// Window of the open Currencies list, shared by its input and rows.
    pub currency_viewport: crate::list_cursor::ListViewport,
    pub equipment_pending_item: Option<EquipmentItemChoice>,
    /// The `-` keypress that opens the menu (Action::OpenMenu, handled in the
    /// input system that runs just before the text handler) also reaches the
    /// menu's `-` page-flip on the same frame. This absorbs exactly that opening
    /// press so the Commands menu lands on page 1, not page 2 (kuluu-bi1s.2).
    pub absorb_open_minus: bool,
    /// The log window while it holds the keys over a menu that
    /// [`MenuStack::admits_log_focus`]. The menu stays drawn, and leaving the
    /// log returns to it with its cursor kept.
    pub log_focus: Option<Box<PassiveCursorState>>,
    /// The intent of the Party row the player chose. The party command owner
    /// takes it in the same frame.
    pub party_request: Option<crate::menu_nav::PartyIntent>,
    /// The party-list member picker. The Party level stays on top while it
    /// owns the keys; [`crate::menu_nav::PartyPickAction::closes_menus`] says
    /// whether it stays drawn.
    pub party_pick: Option<crate::menu_nav::PartyMemberPick>,
    /// Selected search result while the Member List is open above the Party menu.
    pub party_member_list: Option<usize>,
    /// The masks of the open party language list.
    pub party_languages: Option<crate::menu_nav::PartyLanguagesEdit>,
    /// The Member List row's Options box, while it is open.
    pub member_options: Option<crate::menu_nav::RowOptions>,
    /// An Options row the player confirmed, with the name it is about. The
    /// party request owner consumes it.
    pub row_action: Option<Box<(crate::menu_nav::RowAction, String)>>,
    pub level_sync: Option<Box<crate::menu_nav::LevelSyncState>>,
    /// The request-history question while Autogroup waits for its answer.
    pub autogroup_question: Option<crate::menu_nav::AutoGroupQuestion>,
    /// The Search > Area list's cursor and scroll while the list is open
    /// beside the Search rows.
    pub search_area: Option<crate::menu_nav::ListFocus>,
    /// A region's zone list while it is open in place of the area list.
    pub search_zones: Option<crate::menu_nav::ZoneListFocus>,
    /// The Search Results window while it is open on the Search level.
    pub search_results: Option<crate::menu_nav::SearchResultsFocus>,
    /// The Search > Edit Comment flow while it is open on the Search level.
    pub search_comment: Option<Box<crate::search_nav::SearchCommentNav>>,
    /// The open Search criterion window on the Search level.
    pub search_criteria: Option<Box<crate::search_nav::SearchCriteriaNav>>,
    /// The refine menu cursor while the results window has refined the Search rows.
    pub search_refine: Option<usize>,
    /// The Unity, Monstrosity or Comment list while it is open on the Search
    /// level.
    pub search_pick: Option<crate::search_nav::SearchPickNav>,
    /// A search was sent since the Search level opened. The pick lists then
    /// title the help bar with their own names.
    pub search_sent: bool,
    /// The Search level opened from the Help Desk Mentor Search row. The
    /// results window opens alone and Escape returns to the Help Desk.
    pub search_mentor: bool,
}

impl MenuStack {
    /// Records `live` for each level that has no record yet, and drops the
    /// records of closed levels. The reference picks a window's monster or
    /// normal variant when it opens the window, and a job change leaves the
    /// open window as it is
    /// (docs/monstrosity-menu-window-lifetime-implement-d433-w214-20261227.json).
    pub fn latch_monipulator(&mut self, live: bool) {
        let levels = &self.levels;
        self.window_variants
            .retain(|&(depth, kind, _)| levels.get(depth).is_some_and(|level| level.kind == kind));
        for (depth, level) in levels.iter().enumerate() {
            if !self.window_variants.iter().any(|&(at, ..)| at == depth) {
                self.window_variants.push((depth, level.kind, live));
            }
        }
    }

    /// The variant the open window of `kind` was opened with, or `live` when no
    /// such window is recorded.
    pub fn window_monipulator(&self, kind: MenuKind, live: bool) -> bool {
        self.window_variants
            .iter()
            .find(|&&(depth, recorded, _)| {
                recorded == kind && self.levels.get(depth).is_some_and(|l| l.kind == kind)
            })
            .map_or(live, |&(.., variant)| variant)
    }

    /// Whether only the main menu's Commands page is open.
    pub fn is_main_menu(&self) -> bool {
        matches!(self.levels.as_slice(), [level] if level.kind == MenuKind::Root)
    }

    /// Whether the stack starts at the Commands list that the engaged-menu owner keeps open for
    /// a fight.
    pub fn holds_engaged_list(&self) -> bool {
        self.commands
            .is_some_and(|context| context.engaged && context.engaged_menu.is_some())
            && self.levels.first().is_some_and(|level| {
                level.kind
                    == MenuKind::Provided {
                        route: crate::menu_nav::MenuRoute::WorldCommands,
                        page: crate::menu_nav::MenuPageId::ROOT,
                    }
            })
    }

    /// Whether the kept Commands list of a fight is the only menu level.
    pub fn is_engaged_list(&self) -> bool {
        self.levels.len() == 1 && self.holds_engaged_list()
    }

    /// Whether the log window can take the keys over this menu: the main menu's Commands page,
    /// alone or over the engaged list, or that list alone.
    pub fn admits_log_focus(&self) -> bool {
        self.is_main_menu()
            || self.is_engaged_list()
            || (self.levels.len() == 2
                && self.holds_engaged_list()
                && self.levels[1].kind == MenuKind::Root)
    }

    /// Whether the lock-or-rest key keeps its world meaning while this menu is open.
    ///
    /// Reference observation
    /// (docs/event-kneel-menu-answer-lock-key-observations-implement-d433-w197-20261227.json): the
    /// command menu, the main menu, the Items list and the Party list do not consume the key. The
    /// other lists here follow by inference. A menu that takes typed text or binds keys is left
    /// out.
    pub fn leaves_lock_key_to_world(&self) -> bool {
        use crate::menu_nav::MenuRoute;
        self.current().is_some_and(|level| {
            matches!(
                level.kind,
                MenuKind::Root
                    | MenuKind::Magic
                    | MenuKind::Abilities
                    | MenuKind::Items
                    | MenuKind::UsableItems
                    | MenuKind::KeyItemCategories
                    | MenuKind::KeyItems { .. }
                    | MenuKind::Equipment
                    | MenuKind::Status
                    | MenuKind::Party(_)
                    | MenuKind::Provided {
                        route: MenuRoute::WorldCommands | MenuRoute::Magic | MenuRoute::Abilities,
                        ..
                    }
            )
        })
    }

    /// Opens one level without a parent. Its close handler can return directly to World.
    pub fn direct(kind: MenuKind) -> Self {
        Self {
            world_commands_caller: None,
            levels: vec![MenuLevel { kind, cursor: 0 }],
            ..Default::default()
        }
    }

    /// Opens the quick Commands list on `context`.
    pub fn commands(context: crate::commands_context::CommandsContext) -> Self {
        Self {
            commands: Some(context),
            ..Self::direct(MenuKind::Provided {
                route: crate::menu_nav::MenuRoute::WorldCommands,
                page: crate::menu_nav::MenuPageId::ROOT,
            })
        }
    }

    pub fn root() -> Self {
        Self {
            commands: None,
            world_commands_caller: None,
            levels: vec![MenuLevel {
                kind: MenuKind::Root,
                cursor: 0,
            }],
            side_levels: Vec::new(),
            window_variants: Vec::new(),
            active_pane: Pane::Right,
            equipment_container: 0,
            equipment_cursor: 0,
            equipment_viewport: Default::default(),
            currency_viewport: Default::default(),
            equipment_pending_item: None,
            absorb_open_minus: true,
            log_focus: None,
            party_request: None,
            party_pick: None,
            party_member_list: None,
            party_languages: None,
            member_options: None,
            row_action: None,
            level_sync: None,
            autogroup_question: None,
            search_area: None,
            search_zones: None,
            search_results: None,
            search_comment: None,
            search_criteria: None,
            search_refine: None,
            search_pick: None,
            search_sent: false,
            search_mentor: false,
        }
    }

    /// True while a Search sub-flow owns the keys on the Search level.
    pub fn search_flow_open(&self) -> bool {
        self.search_area.is_some()
            || self.search_results.is_some()
            || self.search_comment.is_some()
            || self.search_criteria.is_some()
            || self.search_refine.is_some()
            || self.search_pick.is_some()
    }

    /// Consume the one-shot open-`-` absorb flag; returns true the first time
    /// (the opening frame) and false thereafter.
    pub fn take_absorb_open_minus(&mut self) -> bool {
        std::mem::take(&mut self.absorb_open_minus)
    }

    pub fn current(&self) -> Option<&MenuLevel> {
        self.levels.last()
    }

    pub fn current_mut(&mut self) -> Option<&mut MenuLevel> {
        self.levels.last_mut()
    }

    fn equipment_item_cursor(&self) -> usize {
        self.levels
            .iter()
            .rev()
            .find(|level| level.kind.is_equipment_items())
            .map_or(self.equipment_cursor, |level| level.cursor)
    }

    fn set_equipment_item_cursor(&mut self, cursor: usize) {
        self.equipment_cursor = cursor;
        if let Some(level) = self
            .levels
            .iter_mut()
            .rev()
            .find(|level| level.kind.is_equipment_items())
        {
            level.cursor = cursor;
        }
    }

    /// Rebase selection when a shorter list clamps the viewport.
    /// The entry count includes the storage header.
    pub fn reconcile_equipment_items(&mut self, total: usize) -> bool {
        let cursor = self.equipment_item_cursor();
        let before = (self.equipment_cursor, self.equipment_viewport.start, cursor);
        let start = self.equipment_viewport.start;
        self.equipment_viewport.start =
            start.min(crate::list_cursor::ListViewport::max_start(total));
        let cursor = cursor
            .saturating_sub(start - self.equipment_viewport.start)
            .min(total.saturating_sub(1));
        self.equipment_viewport.follow(cursor, total);
        self.set_equipment_item_cursor(cursor);
        before != (self.equipment_cursor, self.equipment_viewport.start, cursor)
    }

    /// The storage list cursor while that list takes input.
    pub fn held_equipment_items_cursor(&self) -> Option<usize> {
        self.current()
            .is_some_and(|level| level.kind.is_equipment_items())
            .then(|| self.equipment_item_cursor())
    }

    /// Puts the storage list page at the top and keeps the cursor on its line of the window.
    pub fn top_equipment_items(&mut self) {
        let line = self
            .equipment_item_cursor()
            .saturating_sub(self.equipment_viewport.start);
        self.equipment_viewport.start = 0;
        self.set_equipment_item_cursor(line);
    }

    /// Shows the storage list page at `start` with the cursor on `cursor`, as a held scroll grip
    /// asks.
    pub fn drag_equipment_items(&mut self, start: usize, cursor: usize) {
        self.equipment_viewport.start = start;
        self.set_equipment_item_cursor(cursor);
    }

    /// Move within the Equipment list without wrapping or recentering.
    pub fn step_equipment_items(&mut self, total: usize, down: bool) {
        if !self
            .current()
            .is_some_and(|level| level.kind.is_equipment_items())
        {
            return;
        }
        self.reconcile_equipment_items(total);
        let cursor = crate::list_cursor::step_cursor(self.equipment_item_cursor(), total, down);
        self.equipment_viewport.follow(cursor, total);
        self.set_equipment_item_cursor(cursor);
    }

    /// Page the viewport, then select its boundary once it cannot move.
    pub fn page_equipment_items(&mut self, total: usize, forward: bool) {
        if !self
            .current()
            .is_some_and(|level| level.kind.is_equipment_items())
        {
            return;
        }
        self.reconcile_equipment_items(total);
        let start = self.equipment_viewport.start;
        let cursor = self.equipment_item_cursor();
        self.equipment_viewport.page(forward, total);
        let next = self.equipment_viewport.start;
        let cursor = if next > start {
            cursor + next - start
        } else if next < start {
            cursor - (start - next)
        } else if forward {
            total.saturating_sub(1)
        } else {
            0
        };
        self.set_equipment_item_cursor(cursor);
    }

    /// One Up or Down on a Currencies list, wrapping at both ends.
    pub fn step_currency_list(&mut self, total: usize, rows: usize, down: bool) {
        let Some(level) = self.levels.last_mut() else {
            return;
        };
        let last = total.saturating_sub(1);
        level.cursor = match (down, level.cursor) {
            (true, cursor) if cursor >= last => 0,
            (true, cursor) => cursor + 1,
            (false, 0) => last,
            (false, cursor) => cursor - 1,
        };
        self.currency_viewport
            .follow_rows(level.cursor, total, rows);
    }

    /// One Left or Right on a Currencies list.
    pub fn page_currency_list(&mut self, total: usize, rows: usize, forward: bool) {
        let Some(level) = self.levels.last_mut() else {
            return;
        };
        level.cursor = self
            .currency_viewport
            .page_currencies(level.cursor, total, rows, forward);
    }

    pub fn push(&mut self, kind: MenuKind) {
        if matches!(kind, MenuKind::Currencies { .. }) {
            self.currency_viewport = Default::default();
        }
        let cursor = if kind.is_equipment_items() {
            self.equipment_cursor
        } else {
            0
        };
        let depth = self.levels.len();
        self.side_levels.retain(|(marked, _)| *marked < depth);
        self.levels.push(MenuLevel { kind, cursor });
        self.active_pane = Pane::Right;
    }

    /// Opens `kind` beside the current list, as Right does on a row with a
    /// side list. Left on that level goes back, as Cancel does.
    pub fn push_side(&mut self, kind: MenuKind) {
        self.push(kind);
        self.side_levels.push((self.levels.len() - 1, kind));
    }

    /// True when the current level was opened by [`Self::push_side`].
    pub fn current_is_side(&self) -> bool {
        self.current().is_some_and(|level| {
            self.side_levels
                .contains(&(self.levels.len() - 1, level.kind))
        })
    }

    /// The member picker, the Member List, the Level Sync window or the
    /// Autogroup question owns the keys.
    pub fn party_window_open(&self) -> bool {
        self.party_pick.is_some()
            || self.party_member_list.is_some()
            || self.level_sync.is_some()
            || self.autogroup_question.is_some()
    }

    pub fn pop(&mut self) -> bool {
        if self.levels.len() > 1 {
            if let Some(level) = self.current() {
                match level.kind {
                    MenuKind::EquipSlot(_) | MenuKind::EquipInventory => {
                        self.equipment_cursor = level.cursor
                    }
                    MenuKind::Equipment => {
                        self.equipment_container = 0;
                        self.equipment_cursor = 0;
                        self.equipment_viewport = Default::default();
                        self.equipment_pending_item = None;
                    }
                    MenuKind::Party(_) => {
                        self.party_pick = None;
                        self.party_member_list = None;
                        self.member_options = None;
                        self.search_results = None;
                        self.level_sync = None;
                        self.autogroup_question = None;
                    }
                    MenuKind::Search => {
                        self.search_area = None;
                        self.search_zones = None;
                        self.search_results = None;
                        self.search_comment = None;
                        self.search_criteria = None;
                        self.search_refine = None;
                        self.search_pick = None;
                        self.search_sent = false;
                        self.search_mentor = false;
                    }
                    _ => {}
                }
            }
            self.levels.pop();
            let depth = self.levels.len();
            self.side_levels.retain(|(marked, _)| *marked < depth);
            self.active_pane = Pane::Right;
            true
        } else {
            false
        }
    }

    /// Cancel the inventory-first stages without submitting the selected instance.
    pub fn cancel_equipment_flow(&mut self) -> bool {
        match self.current().map(|level| level.kind) {
            Some(MenuKind::Equipment) if self.equipment_pending_item.is_some() => {
                self.equipment_pending_item = None;
                self.push(MenuKind::EquipInventory);
                true
            }
            Some(MenuKind::EquipInventory) => {
                self.pop();
                self.pop();
                true
            }
            _ => false,
        }
    }

    /// Level index a pane renders. Right = the top level; Left = its parent
    /// (or, at depth 1, the Root list itself). Both collapse to level 0 for a
    /// single-level stack, so Root navigation acts on the same cursor either
    /// way while the right column shows a non-interactive preview.
    pub fn pane_level_index(&self, pane: Pane) -> usize {
        match pane {
            Pane::Right => self.levels.len().saturating_sub(1),
            Pane::Left => self.levels.len().saturating_sub(2),
        }
    }

    pub fn active_level_index(&self) -> usize {
        self.pane_level_index(self.active_pane)
    }

    pub fn active_level(&self) -> Option<&MenuLevel> {
        self.levels.get(self.active_level_index())
    }

    pub fn active_level_mut(&mut self) -> Option<&mut MenuLevel> {
        let idx = self.active_level_index();
        self.levels.get_mut(idx)
    }
}

/// Which on-screen window the "active window" cursor (retail's Select-active-
/// window / F key) is focused on. The cycle order below matches how F steps
/// through the windows; World (unfocused) is the wrap-around resting state.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Default)]
pub enum PassiveCursorFocus {
    #[default]
    Chat,
    StatusIcons,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PassiveCursorState {
    pub focus: PassiveCursorFocus,

    /// Selection index into the status-icon ribbon while `focus == StatusIcons`.
    pub status_cursor: usize,

    /// Chat log expanded to the full-screen scrollback window (retail: confirm
    /// on the focused log window expands it, cancel contracts).
    pub chat_expanded: bool,

    /// Highlighted channel tab of the full-screen log, an index into the tabs that
    /// [`kuluu_render_windows::hud::log_view::full_log_tabs`] returns for the chat layout.
    /// Entering the full log resets it.
    pub full_log_tab: usize,

    /// The lines that had arrived when the key opened that tab. A channel tab loads only
    /// the newest of them.
    pub full_log_tab_opened: ChatArrivals,

    /// Line cursor of the full-screen log, counted back from the newest line
    /// (0 is the newest). The view stays fixed while the cursor moves.
    pub full_log_cursor: usize,

    /// Cursor row of the Link character menu while it is open on the line at
    /// `full_log_cursor`. Escape closes it and keeps the line cursor.
    pub link_menu: Option<usize>,

    /// The speaker the open Link menu took from its line. New lines move the
    /// line cursor, so the menu keeps the name it opened with.
    pub link_speaker: Option<SpeakerName>,

    /// The Link menu's last cursor row. The reference reopens the menu on it.
    pub link_row: usize,

    /// A Link row the key handler chose that the Link menu owner carries out.
    pub link_action: Option<LinkAction>,

    /// What the open Link menu's line is, taken with its speaker.
    pub link_line: LinkLine,

    /// The moderation question open over the Link menu. Its owner opens it;
    /// the key handler moves the choice and answers it.
    pub link_confirm: Option<LinkConfirm>,
}

/// The facts of the line the Link menu opened on that its moderation rows are
/// enabled by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LinkLine {
    /// Another player's Assist line.
    pub assist_received: bool,
    /// Its speaker carries a rank icon.
    pub ranked: bool,
}

/// A yes-or-no question about a moderation request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkConfirm {
    pub action: AssistModeration,
    /// The cursor is on Yes. It starts on No.
    pub yes: bool,
}

/// A player name held by value, so the passive cursor state stays `Copy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeakerName {
    len: u8,
    bytes: [u8; Self::CAPACITY],
}

impl SpeakerName {
    const CAPACITY: usize = 32;

    /// `None` for a name longer than a character name can be.
    pub fn new(name: &str) -> Option<Self> {
        let bytes = name.as_bytes();
        let mut held = [0; Self::CAPACITY];
        held.get_mut(..bytes.len())?.copy_from_slice(bytes);
        Some(Self {
            len: bytes.len() as u8,
            bytes: held,
        })
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or_default()
    }
}

/// A Link menu row whose effect needs resources the key handler lacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkAction {
    Target,
    /// Request to join the speaker's party.
    Request,
    CancelRequest,
    /// Name search for the speaker.
    Search,
    /// Warn Player, Thumbs Up or Mute Player was chosen; its owner opens the
    /// question when the row is enabled.
    Moderate(AssistModeration),
    /// The moderation question was answered Yes.
    SendModeration(AssistModeration),
}

impl PassiveCursorState {
    pub fn fresh_chat() -> Self {
        Self {
            focus: PassiveCursorFocus::Chat,
            status_cursor: 0,
            chat_expanded: false,
            full_log_tab: 0,
            full_log_tab_opened: ChatArrivals::default(),
            full_log_cursor: 0,
            link_menu: None,
            link_row: 0,
            link_speaker: None,
            link_action: None,
            link_line: LinkLine::default(),
            link_confirm: None,
        }
    }

    pub fn fresh_status() -> Self {
        Self {
            focus: PassiveCursorFocus::StatusIcons,
            status_cursor: 0,
            chat_expanded: false,
            full_log_tab: 0,
            full_log_tab_opened: ChatArrivals::default(),
            full_log_cursor: 0,
            link_menu: None,
            link_row: 0,
            link_speaker: None,
            link_action: None,
            link_line: LinkLine::default(),
            link_confirm: None,
        }
    }
}

/// Identifies one Commands list that the optional engaged-menu owner keeps open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngagedActionMenuToken(pub u64);

/// Scoped continuation policy; the stack itself retains the Commands parent and row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldCommandsCaller {
    Magic,
    MagicCategories,
    Abilities,
    Trust,
    Items,
    ChatModes,
}

/// Existing World openers supply this witness; it does not classify original actor action-state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldCommandsEntry {
    pub self_id: u32,
    pub zone_generation: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_chat_line_over_items_or_status_reads_as_over_them() {
        let over = |kind| {
            let mut line = ChatBuffer::from_world();
            line.under_menu = Some(Box::new(InputMode::Menu(MenuStack::direct(kind))));
            InputMode::Chat(line)
        };
        assert!(over(MenuKind::Items).items_or_status_under_chat());
        assert!(over(MenuKind::Status).items_or_status_under_chat());
        assert!(!over(MenuKind::Equipment).items_or_status_under_chat());
        assert!(!InputMode::Chat(ChatBuffer::from_world()).items_or_status_under_chat());
        assert!(!InputMode::Menu(MenuStack::direct(MenuKind::Items)).items_or_status_under_chat());
    }

    #[test]
    fn a_battle_target_pick_keeps_its_menu_on_screen() {
        let pick = |action| {
            let menu = InputMode::Menu(MenuStack::root());
            InputMode::SubTarget(SubTargetState::open(action, 0, menu))
        };
        for action in [SubTargetAction::PickSub, SubTargetAction::TypedAttack] {
            assert!(matches!(
                pick(action).menu_presentation(),
                InputMode::Menu(_)
            ));
        }
        assert!(matches!(
            pick(SubTargetAction::Ranged).menu_presentation(),
            InputMode::SubTarget(_)
        ));
    }

    #[test]
    fn leaving_the_search_menu_forgets_that_a_search_was_sent() {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Search);
        stack.search_sent = true;
        assert!(stack.pop());
        assert!(!stack.search_sent);
    }

    /// A focused log sits over the main menu only, and the menu stays the mode.
    #[test]
    fn log_focus_over_the_main_menu_is_the_passive_cursor() {
        let mut stack = MenuStack::root();
        assert!(stack.is_main_menu());
        stack.log_focus = Some(Box::new(PassiveCursorState::fresh_chat()));
        let mode = InputMode::Menu(stack.clone());
        assert!(mode.passive_cursor().is_some());
        stack.push(MenuKind::Status);
        assert!(!stack.is_main_menu());
    }

    /// The kept Commands list of a fight.
    fn engaged_list() -> MenuStack {
        let snapshot = kuluu_snapshot::SceneSnapshot {
            stage: kuluu_snapshot::Stage::InZone,
            self_char_id: Some(3),
            ..Default::default()
        };
        let mut context =
            crate::commands_context::CommandsContext::observe(&snapshot, None, true, false)
                .expect("a character in a zone");
        context.engaged_menu = Some(EngagedActionMenuToken(1));
        MenuStack::commands(context)
    }

    #[test]
    fn only_the_world_and_the_engaged_list_alone_are_the_base() {
        assert!(InputMode::World.at_base());
        assert!(InputMode::Menu(engaged_list()).at_base());

        let changes: [fn(&mut MenuStack); 4] = [
            |stack| stack.push(MenuKind::Root),
            |stack| stack.log_focus = Some(Box::new(PassiveCursorState::fresh_chat())),
            |stack| stack.commands.as_mut().unwrap().engaged = false,
            |stack| stack.commands.as_mut().unwrap().engaged_menu = None,
        ];
        for change in changes {
            let mut stack = engaged_list();
            change(&mut stack);
            assert!(!InputMode::Menu(stack.clone()).at_base(), "{stack:?}");
        }
        assert!(!InputMode::Menu(MenuStack::root()).at_base());
        assert!(!InputMode::Chat(ChatBuffer::from_world()).at_base());
    }

    #[test]
    fn the_log_takes_the_keys_over_the_engaged_list_and_the_main_menu_on_it() {
        let mut stack = engaged_list();
        assert!(stack.admits_log_focus());
        stack.push(MenuKind::Root);
        assert!(stack.admits_log_focus());
        assert!(!stack.is_engaged_list());
        stack.push(MenuKind::Status);
        assert!(!stack.admits_log_focus());

        let mut page = engaged_list();
        page.push(MenuKind::UsableItems);
        assert!(!page.admits_log_focus());
    }

    #[test]
    fn absorb_open_minus_fires_once_then_clears() {
        let mut stack = MenuStack::root();
        assert!(
            stack.take_absorb_open_minus(),
            "opening frame absorbs the '-'"
        );
        assert!(
            !stack.take_absorb_open_minus(),
            "subsequent '-' presses flip pages normally"
        );
    }

    #[test]
    fn direct_map_has_one_level_and_no_opening_key_absorption() {
        let mut stack = MenuStack::direct(MenuKind::Map);
        assert_eq!(stack.levels.len(), 1);
        assert_eq!(stack.current().unwrap().kind, MenuKind::Map);
        assert_eq!(stack.current().unwrap().cursor, 0);
        assert!(!stack.take_absorb_open_minus());
        assert!(!stack.pop());
    }

    #[test]
    fn pushed_stack_does_not_absorb() {
        let mut stack = MenuStack::default();
        assert!(!stack.take_absorb_open_minus());
    }

    fn history_of(lines: &[&str]) -> ChatHistory {
        let mut history = ChatHistory::default();
        for line in lines {
            history.push(line);
        }
        history
    }

    #[test]
    fn chat_editing_preserves_utf8_boundaries() {
        let mut buffer = ChatBuffer::with_prefix("é猫🙂");
        buffer.move_left();
        buffer.backspace();
        assert_eq!(buffer.text, "é🙂");
        assert_eq!(buffer.cursor(), "é".len());
        buffer.insert_text("界\n");
        buffer.delete();
        assert_eq!(buffer.text, "é界");
        buffer.move_home();
        buffer.move_left();
        buffer.backspace();
        assert_eq!(buffer.cursor(), 0);
        buffer.move_right();
        assert_eq!(buffer.cursor(), "é".len());
        buffer.move_end();
        buffer.move_right();
        buffer.delete();
        assert_eq!(buffer.text, "é界");
        assert_eq!(buffer.cursor(), buffer.text.len());
    }

    #[test]
    fn chat_line_keeps_the_first_120_characters_and_drops_the_rest() {
        let first_120: String = (0..120)
            .map(|i| char::from(b'0' + (i % 10) as u8))
            .collect();
        let mut buffer = ChatBuffer::empty();
        buffer.insert_text(&first_120);
        assert_eq!(buffer.text.chars().count(), 120);
        assert_eq!(buffer.text, first_120);
        assert_eq!(buffer.cursor(), 120);

        buffer.insert_text("-./-9");
        assert_eq!(buffer.text, first_120, "overflow characters are dropped");
        assert_eq!(buffer.cursor(), 120);

        buffer.backspace();
        buffer.insert_text("X");
        assert_eq!(buffer.text.chars().count(), 120);
        assert!(buffer.text.ends_with('X'), "deleting reopens room");
    }

    #[test]
    fn chat_line_limit_counts_unicode_scalar_values() {
        let mut buffer = ChatBuffer::empty();
        buffer.insert_text(&"界".repeat(120));
        buffer.insert_text("x");
        assert_eq!(buffer.text.chars().count(), 120);
        assert!(!buffer.text.contains('x'));
        assert_eq!(CHAT_LINE_LIMIT.remaining(&"界".repeat(119)), 1);
        assert_eq!(CHAT_LINE_LIMIT.max_chars(), 120);
        assert_eq!(ChatLineLimit::default(), ChatLineLimit::REFERENCE);
    }

    #[test]
    fn history_recall_and_draft_restoration_place_the_caret_at_the_end() {
        let history = history_of(&["caret"]);
        let mut buffer = ChatBuffer::with_prefix("/draft");
        buffer.move_left();
        buffer.move_left();
        buffer.recall_older(&history);
        buffer.insert_text("x");
        assert_eq!(buffer.text, "caretx");
        buffer.recall_newer(&history);
        assert_eq!(buffer.text, "/draft");
        assert_eq!(buffer.cursor(), buffer.text.len());
        buffer.insert_text("x");
        assert_eq!(buffer.text, "/draftx");
        assert_eq!(history.get(0), Some("caret"));
    }

    #[test]
    fn history_pages_newest_first_and_clamps_at_the_oldest() {
        let history = history_of(&["/heal", "hello", "/tell Zilart hi"]);
        let mut buffer = ChatBuffer::empty();

        buffer.recall_older(&history);
        assert_eq!(buffer.text, "/tell Zilart hi");
        buffer.recall_older(&history);
        assert_eq!(buffer.text, "hello");
        buffer.recall_older(&history);
        assert_eq!(buffer.text, "/heal");

        buffer.recall_older(&history);
        assert_eq!(buffer.text, "/heal", "oldest entry holds");
    }

    #[test]
    fn paging_forward_restores_the_stashed_draft() {
        let history = history_of(&["/heal"]);
        let mut buffer = ChatBuffer::empty();
        buffer.text = "half typed".into();

        buffer.recall_older(&history);
        assert_eq!(buffer.text, "/heal");

        buffer.recall_newer(&history);
        assert_eq!(buffer.text, "half typed");
        assert_eq!(buffer.history_pos, None);

        buffer.recall_newer(&history);
        assert_eq!(buffer.text, "half typed", "already at the fresh line");
    }

    #[test]
    fn empty_history_leaves_the_line_alone() {
        let history = ChatHistory::default();
        let mut buffer = ChatBuffer::empty();
        buffer.text = "typing".into();

        buffer.recall_older(&history);
        buffer.recall_newer(&history);

        assert_eq!(buffer.text, "typing");
        assert_eq!(buffer.history_pos, None);
        assert_eq!(buffer.draft, None);
    }

    #[test]
    fn blank_and_repeated_lines_are_not_recorded() {
        let history = history_of(&["/heal", "/heal", "   ", ""]);
        assert_eq!(history.len(), 1);
        assert_eq!(history.get(0), Some("/heal"));
    }

    #[test]
    fn history_is_capped_at_the_max() {
        let lines: Vec<String> = (0..CHAT_HISTORY_MAX + 8)
            .map(|i| format!("/l {i}"))
            .collect();
        let mut history = ChatHistory::default();
        for line in &lines {
            history.push(line);
        }

        assert_eq!(history.len(), CHAT_HISTORY_MAX);
        assert_eq!(history.get(0).map(str::to_string), lines.last().cloned());
        assert_eq!(history.get(CHAT_HISTORY_MAX), None);
    }
}

#[cfg(test)]
mod side_level_tests {
    use super::*;

    #[test]
    fn a_side_mark_ends_with_its_level() {
        let mut stack = MenuStack::root();
        assert!(!stack.current_is_side());
        stack.push_side(MenuKind::Equipment);
        assert!(stack.current_is_side());
        stack.push(MenuKind::EquipInventory);
        assert!(!stack.current_is_side());
        stack.pop();
        assert!(stack.current_is_side());
        stack.pop();
        stack.push(MenuKind::Equipment);
        assert!(!stack.current_is_side());
    }

    #[test]
    fn a_side_mark_does_not_pass_to_a_level_put_in_its_place() {
        let mut stack = MenuStack::root();
        stack.push_side(MenuKind::Equipment);
        stack.levels.pop();
        stack.levels.push(MenuLevel {
            kind: MenuKind::EquipInventory,
            cursor: 0,
        });
        assert!(!stack.current_is_side());
    }
}

#[cfg(test)]
mod window_variant_tests {
    use super::*;

    #[test]
    fn an_open_window_keeps_the_variant_it_opened_with() {
        let mut stack = MenuStack::root();
        stack.latch_monipulator(false);
        stack.push(MenuKind::Status);
        stack.latch_monipulator(false);
        // A job change while the window is open.
        stack.latch_monipulator(true);
        assert!(!stack.window_monipulator(MenuKind::Status, true));
        assert!(!stack.window_monipulator(MenuKind::Root, true));

        // Closed and opened again, it takes the variant in force then.
        stack.levels.pop();
        stack.latch_monipulator(true);
        assert!(!stack.window_monipulator(MenuKind::Root, true));
        stack.push(MenuKind::Status);
        assert!(stack.window_monipulator(MenuKind::Status, true));
        stack.latch_monipulator(true);
        assert!(stack.window_monipulator(MenuKind::Status, false));

        // A zone-in closes every menu, so nothing carries over.
        let fresh = MenuStack::direct(MenuKind::Status);
        assert!(!fresh.window_monipulator(MenuKind::Status, false));
        assert!(!InputMode::World.window_monipulator(MenuKind::Status, false));
    }
}

#[cfg(test)]
mod equipment_viewport_tests {
    #[test]
    fn a_command_range_has_a_band_under_the_ceiling() {
        use super::{CommandRange, CommandReach, CommandSpan, ATTACK_COMMAND_RANGE};
        let cure = CommandRange::of_record_code(12).unwrap();
        assert_eq!(cure.yalms, 20.0);
        // Cure at the measured distances; range code 12 and radius 0.4 each
        // are assumed, not read
        // (docs/sub-target-range-colour-research-implement-d433-w345-20261228.md).
        for (distance, want) in [
            (19.8, CommandReach::Within),
            (20.0, CommandReach::Within),
            (20.2, CommandReach::Within),
            (20.45, CommandReach::AtLimit),
            (20.7, CommandReach::AtLimit),
            (21.2, CommandReach::AtLimit),
            (21.6, CommandReach::Beyond),
            (22.0, CommandReach::Beyond),
            (24.2, CommandReach::Beyond),
            (26.5, CommandReach::Beyond),
        ] {
            let span = CommandSpan::level(distance, 0.8);
            assert_eq!(CommandReach::of(span, cure), want, "{distance}");
        }
        for (distance, want) in [(24.9, CommandReach::Within), (25.1, CommandReach::Beyond)] {
            let span = CommandSpan::level(distance, 0.8);
            assert_eq!(
                CommandReach::of(span, ATTACK_COMMAND_RANGE),
                want,
                "{distance}"
            );
        }
        let above = CommandSpan {
            flat: 10.0,
            full: 26.0,
            radii: 0.0,
        };
        assert_eq!(CommandReach::of(above, cure), CommandReach::Within);
        assert_eq!(
            CommandReach::of(above, ATTACK_COMMAND_RANGE),
            CommandReach::Beyond
        );
    }

    use super::*;

    fn list() -> MenuStack {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        stack.push(MenuKind::EquipInventory);
        stack
    }
    fn state(stack: &MenuStack) -> (usize, usize) {
        (
            stack.current().unwrap().cursor,
            stack.equipment_viewport.start,
        )
    }
    #[test]
    fn equipment_pages_retain_screen_row_then_snap_at_scroll_boundaries() {
        let mut stack = list();
        for expected in [(10, 10), (11, 11), (20, 11)] {
            stack.page_equipment_items(21, true);
            assert_eq!(state(&stack), expected);
        }
        for expected in [(10, 1), (9, 0), (0, 0)] {
            stack.page_equipment_items(21, false);
            assert_eq!(state(&stack), expected);
        }
        stack.step_equipment_items(21, true);
        stack.page_equipment_items(21, true);
        assert_eq!(state(&stack), (11, 10));
        stack.page_equipment_items(21, true);
        assert_eq!(state(&stack), (12, 11));
        stack.page_equipment_items(21, false);
        assert_eq!(state(&stack), (2, 1));
        stack.page_equipment_items(21, false);
        assert_eq!(state(&stack), (1, 0));
    }
    #[test]
    fn equipment_step_clamps_and_reverse_navigation_keeps_the_viewport() {
        let mut stack = list();
        for _ in 0..21 {
            stack.step_equipment_items(21, true);
        }
        assert_eq!(state(&stack), (20, 11));
        for _ in 0..7 {
            stack.step_equipment_items(21, false);
        }
        assert_eq!(state(&stack), (13, 11));
        for _ in 0..21 {
            stack.step_equipment_items(21, false);
        }
        assert_eq!(state(&stack), (0, 0));
        stack.page_equipment_items(4, true);
        assert_eq!(state(&stack), (3, 0));
        stack.page_equipment_items(4, false);
        assert_eq!(state(&stack), (0, 0));
    }
    #[test]
    fn equipment_filter_clamping_rebases_selection_and_growth_preserves_it() {
        let mut stack = list();
        for _ in 0..20 {
            stack.step_equipment_items(21, true);
        }
        for _ in 0..7 {
            stack.step_equipment_items(21, false);
        }
        stack.pop();
        stack.push(MenuKind::EquipSlot(0));
        stack.reconcile_equipment_items(4);
        assert_eq!(state(&stack), (2, 0));
        stack.pop();
        stack.reconcile_equipment_items(21);
        stack.push(MenuKind::EquipInventory);
        assert_eq!(state(&stack), (2, 0));
        stack.current_mut().unwrap().cursor = 12;
        stack.equipment_viewport.start = 4;
        stack.pop();
        stack.reconcile_equipment_items(21);
        stack.push(MenuKind::EquipInventory);
        assert_eq!(state(&stack), (12, 4));
        stack.cancel_equipment_flow();
        assert_eq!(stack.equipment_cursor, 0);
        assert_eq!(stack.equipment_viewport.start, 0);
        assert_eq!(stack.current().unwrap().kind, MenuKind::Root);
    }
}
