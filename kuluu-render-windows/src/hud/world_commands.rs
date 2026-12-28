//! The Commands pages: their rows, and how the quick Commands panel shows them.
//! Shared navigation owns every row interaction.

use super::catalogue_menu::{self, CataloguePageContext};
use super::commands_context::{CommandsContext, CommandsTargetKind, ConflictPick};
use super::menu_list::NoteIcon;
use super::menu_navigation::*;
use super::quick_commands::{PaneView, ProviderHit, RowView, PANES, PANE_ROWS};
use crate::catalogue_text::WorldCommandsHelp;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

pub const CHAT_MODES: MenuPageId = MenuPageId(1);
pub const MAGIC_CATEGORIES: MenuPageId = MenuPageId(0x1_0000);
pub const ABILITY_CATEGORIES: MenuPageId = MenuPageId(0x1_0000);
pub const MAGIC_ALL: MenuPageId = MenuPageId(0x1_0001);
pub const MAGIC_TRUST: MenuPageId = MenuPageId(0x1_0002);
pub const MAGIC_CATEGORY_BASE: u64 = 0x1_0100;
pub fn magic_category_page(category: catalogue_menu::MagicCategory) -> MenuPageId {
    MenuPageId(MAGIC_CATEGORY_BASE + u64::from(category.discriminator()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldChatMode {
    Say,
    Tell,
    Party,
    Linkshell1,
    Linkshell2,
    Unity,
    Shout,
}
impl WorldChatMode {
    pub const ALL: [Self; 7] = [
        Self::Say,
        Self::Tell,
        Self::Party,
        Self::Linkshell1,
        Self::Linkshell2,
        Self::Unity,
        Self::Shout,
    ];
    pub fn id(self) -> MenuRowId {
        MenuRowId(101 + self as u64)
    }
    pub fn from_id(id: MenuRowId) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.id() == id)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Say => "Say",
            Self::Tell => "Tell",
            Self::Party => "Party",
            Self::Linkshell1 => "Linkshell",
            Self::Linkshell2 => "Linkshell2",
            Self::Unity => "Unity",
            Self::Shout => "Shout",
        }
    }
    pub fn for_channel(channel: kuluu_render_ui::input_mode::ChatComposeChannel) -> Self {
        use kuluu_render_ui::input_mode::ChatComposeChannel as Channel;
        match channel {
            Channel::Say => Self::Say,
            Channel::Party => Self::Party,
            Channel::Linkshell1 => Self::Linkshell1,
            Channel::Linkshell2 => Self::Linkshell2,
            Channel::Unity => Self::Unity,
            Channel::Shout => Self::Shout,
            Channel::Tell => Self::Tell,
        }
    }
}

/// What the Chat selector shows after a mode's label, and what the composer
/// tab shows after the channel: a shell, Unity or recipient name, its colour,
/// and a Linkshell pearl. The Commands route owner writes it from the current
/// chat sources. A mode it does not list shows its label alone.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct ChatModeDetails(pub Vec<(WorldChatMode, ChatModeDetail)>);

impl ChatModeDetails {
    pub fn get(&self, mode: WorldChatMode) -> Option<&ChatModeDetail> {
        self.0
            .iter()
            .find(|(listed, _)| *listed == mode)
            .map(|(_, detail)| detail)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChatModeDetail {
    pub text: String,
    pub tint: ChatDetailTint,
    /// The pearl drawn before the text.
    pub pearl: Option<Color>,
}

/// A detail colour of the reference Chat selector: the neutral text colour
/// scaled per channel by `n / 128`, as the reference tints its glyph vertex
/// colour (docs/chat-status-art-observations.json `colors`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChatDetailTint(pub [u8; 3]);

impl ChatDetailTint {
    pub fn colour(self) -> Color {
        let text = crate::hud::style::theme::TEXT.to_srgba();
        let scale = |channel: f32, n: u8| (channel * f32::from(n) / 128.0).min(1.0);
        Color::Srgba(Srgba {
            red: scale(text.red, self.0[0]),
            green: scale(text.green, self.0[1]),
            blue: scale(text.blue, self.0[2]),
            alpha: text.alpha,
        })
    }
}

/// The selector's detail tints. All but [`TELL`](chat_detail_tint::TELL)
/// are the original's packed vertex tints.
pub mod chat_detail_tint {
    use super::ChatDetailTint;

    /// "No Linkshell" and a Unity name while Unity chat is Active.
    pub const NAME: ChatDetailTint = ChatDetailTint([128, 128, 128]);
    /// A Unity name while Unity chat is Inactive.
    pub const UNITY_INACTIVE: ChatDetailTint = ChatDetailTint([64, 64, 64]);
    pub const NO_UNITY: ChatDetailTint = ChatDetailTint([128, 48, 64]);
    /// An equipped shell's name, and the nation label of the chat bypass.
    pub const LINKSHELL: ChatDetailTint = ChatDetailTint([128, 96, 96]);
    /// The Tell mode's name on the Tell row, estimated by eye from the green
    /// name in the reference frames.
    pub const TELL_MODE: ChatDetailTint = ChatDetailTint([67, 128, 67]);
    /// The current target on the Tell row, from frame peaks only: (208, 208, 114) against
    /// (209, 209, 219) for the neutral text.
    pub const TELL: ChatDetailTint = ChatDetailTint([128, 128, 67]);
}

/// The pearl colour of a Linkshell with group colour `levels` (red, green,
/// blue, each 0 to 15). Level `n` scales the pearl's base colour by
/// (56 + 13n) / 128, the scale the reference pearls show.
pub fn pearl_colour(levels: [u8; 3]) -> Color {
    const BASE: [u16; 3] = [222, 188, 186];
    let [r, g, b] = std::array::from_fn(|channel| {
        let scale = 56 + 13 * u16::from(levels[channel].min(15));
        (BASE[channel] * scale / 128).min(255) as u8
    });
    Color::srgb_u8(r, g, b)
}

/// A row of the Commands list. Chat to Items are the list with no target;
/// the others depend on what the list was opened on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldCommand {
    Chat,
    Magic,
    Abilities,
    Trust,
    Items,
    Attack,
    SwitchTarget,
    Disengage,
    Trade,
    Check,
    Open,
    Fish,
    Dig,
    Dismount,
    Treasure,
    /// Stands where Disengage was after Right on it.
    CallForHelp,
    /// The Conflict rows of the self list.
    Quarry,
    Scout,
    Sprint,
}
impl WorldCommand {
    pub const ALL: [Self; 19] = [
        Self::Chat,
        Self::Magic,
        Self::Abilities,
        Self::Trust,
        Self::Items,
        Self::Attack,
        Self::SwitchTarget,
        Self::Disengage,
        Self::Trade,
        Self::Check,
        Self::Open,
        Self::Fish,
        Self::Dig,
        Self::Dismount,
        Self::Treasure,
        Self::CallForHelp,
        Self::Quarry,
        Self::Scout,
        Self::Sprint,
    ];
    /// The list with no target.
    pub const UNTARGETED: [Self; 5] = [
        Self::Chat,
        Self::Magic,
        Self::Abilities,
        Self::Trust,
        Self::Items,
    ];
    pub fn id(self) -> MenuRowId {
        MenuRowId(self as u64 + 1)
    }
    pub fn from_id(id: MenuRowId) -> Option<Self> {
        Self::ALL.into_iter().find(|row| row.id() == id)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Chat => "Chat",
            Self::Magic => "Magic",
            Self::Abilities => "Abilities",
            Self::Trust => "Trust",
            Self::Items => "Items",
            Self::Attack => "Attack",
            Self::SwitchTarget => "Switch Target",
            Self::Disengage => "Disengage",
            Self::Trade => "Trade",
            Self::Check => "Check",
            Self::Open => "Open",
            Self::Fish => "Fish",
            Self::Dig => "Dig",
            Self::Dismount => "Dismount",
            Self::Treasure => "Treasure",
            Self::CallForHelp => "Call for Help",
            Self::Quarry => "Quarry",
            Self::Scout => "Scout",
            Self::Sprint => "Sprint",
        }
    }
    /// The help line for the row in `context`. Open has none.
    pub fn help(self, context: &CommandsContext) -> Option<WorldCommandsHelp> {
        use CommandsTargetKind as Kind;
        let player = matches!(context.target_kind, Kind::SelfPc | Kind::Pc);
        // The reference's monipulator keeps the plain chat line on itself.
        let monster_self = context.monipulator && context.target_kind == Kind::SelfPc;
        Some(match self {
            Self::Chat if player && !monster_self => WorldCommandsHelp::ChatTell,
            Self::Chat => WorldCommandsHelp::Chat,
            Self::Magic => WorldCommandsHelp::Magic,
            Self::Abilities => WorldCommandsHelp::Abilities,
            Self::Trust => WorldCommandsHelp::Trust,
            Self::Items => WorldCommandsHelp::Items,
            Self::Attack if context.mounted => WorldCommandsHelp::AttackMounted,
            Self::Attack => WorldCommandsHelp::Attack,
            Self::SwitchTarget => WorldCommandsHelp::SwitchTarget,
            Self::Disengage => WorldCommandsHelp::Disengage,
            Self::CallForHelp => WorldCommandsHelp::CallForHelp,
            Self::Trade => WorldCommandsHelp::Trade,
            Self::Check if player => WorldCommandsHelp::CheckEquipment,
            Self::Check => WorldCommandsHelp::CheckStrength,
            Self::Open => return None,
            Self::Fish => WorldCommandsHelp::Fish,
            Self::Dig => WorldCommandsHelp::Dig,
            Self::Dismount => WorldCommandsHelp::Dismount,
            Self::Treasure => WorldCommandsHelp::Treasure,
            Self::Quarry => WorldCommandsHelp::Quarry,
            Self::Scout => WorldCommandsHelp::Scout,
            Self::Sprint => WorldCommandsHelp::Sprint,
        })
    }
    /// Right on the row opens a list beside Commands.
    pub fn opens_sideways(self) -> bool {
        matches!(self, Self::Chat | Self::Magic)
    }
    /// The row carries the side arrow. Right on a player's Disengage opens no
    /// list: it swaps the row for Call for Help and back unless `/blockhelp` is
    /// on. A monipulator's Disengage has none.
    pub fn shows_side_arrow(self, monipulator: bool) -> bool {
        self.opens_sideways()
            || (!monipulator && matches!(self, Self::Disengage | Self::CallForHelp))
    }
}

/// A row as the list shows it in one context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandRow {
    pub command: WorldCommand,
    pub enabled: bool,
    /// Why the row is disabled.
    pub note: Option<&'static str>,
}

const OUT_OF_RANGE: &str = kuluu_snapshot::prompt_text::TARGET_OUT_OF_RANGE;

/// The Commands rows for `context`, in list order. An NPC has none: confirm
/// talks to it.
///
/// docs/quick-commands-observations.json records the reference lists. The
/// lists for another player, a door and fishing are not observed there and
/// keep the rows this client had. A paired trial on a mount with no Dig row
/// showed a rider with another player targeted: Chat, Dismount, Check. A
/// rider with a door, a pet or an NPC targeted, or engaged with an enemy, is
/// not observed.
pub fn command_rows(context: &CommandsContext) -> Vec<CommandRow> {
    use CommandsTargetKind as Kind;
    use WorldCommand as C;
    let row = |command| CommandRow {
        command,
        enabled: true,
        note: None,
    };
    let reached = |command| CommandRow {
        command,
        enabled: context.in_range,
        note: (!context.in_range).then_some(OUT_OF_RANGE),
    };
    if context.mounted {
        // The reference lists Dig only where its dig rule holds.
        let dig = (context.chocobo && !context.dig_refused).then(|| row(C::Dig));
        let riding = |first, last| {
            [Some(row(first)), dig, Some(row(last))]
                .into_iter()
                .flatten()
                .collect()
        };
        match context.target_kind {
            Kind::SelfPc => return riding(C::Chat, C::Dismount),
            Kind::None if context.target.is_none() => return riding(C::Chat, C::Dismount),
            Kind::Mob if !context.engaged => return riding(C::Attack, C::Check),
            Kind::Pc => {
                let mut rows: Vec<CommandRow> = riding(C::Chat, C::Dismount);
                rows.push(row(C::Check));
                return rows;
            }
            _ => {}
        }
    }
    // The monipulator's self action list (`mp_pmode`).
    let on_self = match context.target_kind {
        Kind::SelfPc => true,
        Kind::None => context.target.is_none(),
        _ => false,
    };
    if context.monipulator && on_self {
        return [C::Chat, C::Magic, C::Abilities].map(row).to_vec();
    }
    let mut rows: Vec<CommandRow> = match context.target_kind {
        Kind::Npc => return Vec::new(),
        Kind::Door => return vec![reached(C::Open)],
        // The reference leaves Chat out of the list on a pet.
        Kind::None if context.target.is_some() => C::UNTARGETED
            .into_iter()
            .filter(|command| *command != C::Chat)
            .map(row)
            .collect(),
        Kind::None => C::UNTARGETED.map(row).to_vec(),
        Kind::SelfPc => {
            let mut rows = C::UNTARGETED.map(row).to_vec();
            match context.conflict {
                Some(ConflictPick::Scout) => rows.extend([row(C::Quarry), row(C::Scout)]),
                Some(ConflictPick::Sprint) => rows.extend([row(C::Quarry), row(C::Sprint)]),
                None => rows.push(row(C::Trade)),
            }
            rows.push(row(C::Check));
            rows
        }
        Kind::Pc => {
            let mut rows = C::UNTARGETED.map(row).to_vec();
            rows.extend([reached(C::Trade), row(C::Check)]);
            rows
        }
        Kind::Mob if context.engaged => [
            C::SwitchTarget,
            C::Magic,
            C::Abilities,
            C::Trust,
            C::Items,
            C::Disengage,
            C::Check,
        ]
        .map(row)
        .to_vec(),
        Kind::Mob => [
            C::Attack,
            C::Magic,
            C::Abilities,
            C::Trust,
            C::Items,
            C::Check,
        ]
        .map(row)
        .to_vec(),
    };
    // The monipulator's list on an enemy, engaged or not
    // (docs/monstrosity-menu-reopen-and-engage-implement-d433-w221-20261227.json).
    if context.monipulator && context.target_kind == Kind::Mob {
        rows.retain(|row| !matches!(row.command, C::Trust | C::Items));
    }
    // While the pool holds items the reference lists Treasure after Items,
    // and after Trade when Trade follows Items: "Items, Treasure, Check" on
    // an enemy and "Items, Trade, Treasure, Check" on a party member. The
    // untargeted list is not observed; Treasure is last there, after Items,
    // so that the pool stays reachable.
    if context.treasure {
        let after = rows
            .iter()
            .rposition(|row| matches!(row.command, C::Items | C::Trade));
        if let Some(at) = after {
            rows.insert(at + 1, row(C::Treasure));
        }
    }
    if context.call_for_help {
        for swapped in rows.iter_mut().filter(|row| row.command == C::Disengage) {
            swapped.command = C::CallForHelp;
        }
    }
    if context.can_fish {
        let at = rows
            .iter()
            .position(|row| row.command == C::Check)
            .unwrap_or(rows.len());
        rows.insert(at, row(C::Fish));
    }
    rows
}

/// The Dismount confirmation page of the Commands route.
pub const DISMOUNT_CONFIRM: MenuPageId = MenuPageId(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DismountAnswer {
    Yes,
    No,
}
impl DismountAnswer {
    pub const ALL: [Self; 2] = [Self::Yes, Self::No];
    pub const QUESTION: &str = "Dismount?";
    pub fn id(self) -> MenuRowId {
        MenuRowId(201 + self as u64)
    }
    pub fn from_id(id: MenuRowId) -> Option<Self> {
        Self::ALL.into_iter().find(|answer| answer.id() == id)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Yes => "Yes",
            Self::No => "No",
        }
    }
}

/// Registration capability. Without it the provider pages use the generic menu surface.
#[derive(Resource)]
pub struct WorldCommandsPresentationAvailable;
pub struct WorldCommandsPresentationPlugin;
impl Plugin for WorldCommandsPresentationPlugin {
    fn build(&self, app: &mut App) {
        // The shared core routes presses and hovers on provider rows.
        catalogue_menu::install_core(app);
        app.insert_resource(WorldCommandsPresentationAvailable);
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct WorldCommandsRight(pub MenuRowSelection);

/// Whether the quick Commands panel draws the Commands pages. Providers
/// publish [`MenuSurface::FeatureOwned`] when it does.
#[derive(SystemParam)]
pub struct WorldCommandsSurface<'w> {
    presenter: Option<Res<'w, WorldCommandsPresentationAvailable>>,
}
impl WorldCommandsSurface<'_> {
    pub fn ready(&self) -> bool {
        self.presenter.is_some()
    }
    /// The panel draws the category lists that open from Commands.
    pub fn context_ready(&self, context: CataloguePageContext) -> bool {
        self.ready()
            && matches!(
                context,
                CataloguePageContext::WorldMagicCategories
                    | CataloguePageContext::WorldAbilityCategories
            )
    }
}

const ROOT: MenuKind = MenuKind::Provided {
    route: MenuRoute::WorldCommands,
    page: MenuPageId::ROOT,
};

fn pane(
    projection: &MenuProjection,
    cursor: usize,
    focused: bool,
    sideways: &[MenuRowId],
    notes: &[(MenuRowId, &'static str)],
) -> PaneView {
    PaneView {
        question: None,
        rows: projection
            .rows
            .iter()
            .take(PANE_ROWS)
            .enumerate()
            .map(|(slot, row)| RowView {
                label: row.label.clone(),
                note: notes
                    .iter()
                    .find(|(id, _)| *id == row.id)
                    .map(|(_, note)| (*note).into()),
                note_tint: None,
                note_icon: None,
                enabled: row.enabled,
                sideways: sideways.contains(&row.id),
                selection: Some(ProviderHit {
                    selection: MenuRowSelection {
                        projection: projection.key,
                        row: row.id,
                    },
                    slot,
                    inactive: !focused,
                }),
            })
            .collect(),
        cursor: cursor.min(projection.rows.len().saturating_sub(1)),
        focused,
    }
}

/// The Commands pages the quick Commands panel draws for `mode`: Commands
/// alone, Commands with its chat modes, its magic categories or the Dismount
/// question to the right, or the ability categories in its place. `None`
/// when another surface owns the current page.
pub(super) fn panes(
    mode: &InputMode,
    providers: Option<&MenuProviders>,
    details: Option<&ChatModeDetails>,
) -> Option<[Option<PaneView>; PANES]> {
    let InputMode::Menu(stack) = mode.menu_presentation() else {
        return None;
    };
    let providers = providers?;
    let current = stack.current()?;
    let owned = |route, page| {
        providers
            .projection(route, page)
            .filter(|projection| projection.presentation.surface == MenuSurface::FeatureOwned)
    };
    let parent = |focused: bool| {
        let level = stack.levels.iter().find(|level| level.kind == ROOT)?;
        let projection = owned(MenuRoute::WorldCommands, MenuPageId::ROOT)?;
        let rows = stack
            .commands
            .as_ref()
            .map(command_rows)
            .unwrap_or_default();
        let monipulator = stack
            .commands
            .as_ref()
            .is_some_and(|context| context.monipulator);
        let sideways: Vec<_> = WorldCommand::ALL
            .into_iter()
            .filter(|command| command.shows_side_arrow(monipulator))
            .map(WorldCommand::id)
            .collect();
        let notes: Vec<_> = rows
            .iter()
            .filter_map(|row| Some((row.command.id(), row.note?)))
            .collect();
        Some(pane(projection, level.cursor, focused, &sideways, &notes))
    };
    match current.kind {
        kind if kind == ROOT => Some([Some(parent(true)?), None]),
        // The full Commands menu opened over the list leaves the list drawn.
        MenuKind::Root if stack.levels.first().is_some_and(|level| level.kind == ROOT) => {
            Some([Some(parent(false)?), None])
        }
        MenuKind::Provided {
            route: MenuRoute::WorldCommands,
            page: CHAT_MODES,
        } => {
            let child = owned(MenuRoute::WorldCommands, CHAT_MODES)?;
            let mut view = pane(
                child,
                current.cursor,
                true,
                &[WorldChatMode::Tell.id()],
                &[],
            );
            if let Some(details) = details {
                for row in &mut view.rows {
                    let Some(mode) = row
                        .selection
                        .and_then(|hit| WorldChatMode::from_id(hit.selection.row))
                    else {
                        continue;
                    };
                    if let Some(detail) = details.get(mode) {
                        row.note = Some(detail.text.clone());
                        row.note_tint = Some(detail.tint.colour());
                        // The reference Tell row marks its recipient with
                        // a red arrow.
                        row.note_icon = if mode == WorldChatMode::Tell {
                            Some(NoteIcon::Arrow)
                        } else {
                            detail.pearl.map(NoteIcon::Pearl)
                        };
                    }
                }
            }
            Some([Some(parent(false)?), Some(view)])
        }
        MenuKind::Provided {
            route: MenuRoute::WorldCommands,
            page: DISMOUNT_CONFIRM,
        } => {
            let confirm = owned(MenuRoute::WorldCommands, DISMOUNT_CONFIRM)?;
            let mut view = pane(confirm, current.cursor, true, &[], &[]);
            view.question = Some(DismountAnswer::QUESTION.into());
            Some([Some(parent(false)?), Some(view)])
        }
        MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MAGIC_CATEGORIES,
        } => {
            let child = owned(MenuRoute::Magic, MAGIC_CATEGORIES)?;
            Some([
                Some(parent(false)?),
                Some(pane(child, current.cursor, true, &[], &[])),
            ])
        }
        MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: ABILITY_CATEGORIES,
        } => {
            let child = owned(MenuRoute::Abilities, ABILITY_CATEGORIES)?;
            Some([Some(pane(child, current.cursor, true, &[], &[])), None])
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(target_kind: CommandsTargetKind) -> CommandsContext {
        CommandsContext {
            entry: kuluu_render_ui::input_mode::WorldCommandsEntry {
                self_id: 3,
                zone_generation: 7,
            },
            target: (target_kind != CommandsTargetKind::None).then_some(9),
            target_kind,
            in_range: true,
            engaged: false,
            can_fish: false,
            treasure: false,
            mounted: false,
            chocobo: false,
            dig_refused: false,
            monipulator: false,
            call_for_help: false,
            conflict: None,
            engaged_menu: None,
        }
    }

    fn commands_of(context: &CommandsContext) -> Vec<WorldCommand> {
        command_rows(context)
            .iter()
            .map(|row| row.command)
            .collect()
    }

    #[test]
    fn a_monipulator_lists_chat_magic_and_abilities_on_itself() {
        use WorldCommand as C;
        for kind in [CommandsTargetKind::SelfPc, CommandsTargetKind::None] {
            let monster = CommandsContext {
                monipulator: true,
                ..context(kind)
            };
            assert_eq!(commands_of(&monster), [C::Chat, C::Magic, C::Abilities]);
            assert_eq!(C::Chat.help(&monster), Some(WorldCommandsHelp::Chat));
        }
        let other = CommandsContext {
            monipulator: true,
            ..context(CommandsTargetKind::Pc)
        };
        assert_eq!(
            commands_of(&other),
            commands_of(&context(CommandsTargetKind::Pc))
        );
    }

    #[test]
    fn a_monipulator_lists_neither_trust_nor_items_on_an_enemy() {
        use WorldCommand as C;
        let monster = |engaged| CommandsContext {
            monipulator: true,
            engaged,
            ..context(CommandsTargetKind::Mob)
        };
        assert_eq!(
            commands_of(&monster(false)),
            [C::Attack, C::Magic, C::Abilities, C::Check]
        );
        assert_eq!(
            commands_of(&monster(true)),
            [
                C::SwitchTarget,
                C::Magic,
                C::Abilities,
                C::Disengage,
                C::Check
            ]
        );
    }

    #[test]
    fn a_pet_target_lists_no_chat_row() {
        use WorldCommand as C;
        let pet = CommandsContext {
            target: Some(9),
            ..context(CommandsTargetKind::None)
        };
        assert_eq!(
            commands_of(&pet),
            [C::Magic, C::Abilities, C::Trust, C::Items]
        );
    }

    #[test]
    fn rows_have_distinct_stable_ids() {
        let ids: Vec<_> = WorldCommand::ALL.iter().map(|row| row.id().0).collect();
        assert_eq!(ids, (1..=19).collect::<Vec<_>>());
        assert_eq!(
            WorldCommand::from_id(MenuRowId(1)),
            Some(WorldCommand::Chat)
        );
        assert_eq!(
            WorldCommand::from_id(MenuRowId(5)),
            Some(WorldCommand::Items)
        );
        assert!(WorldCommand::from_id(MenuRowId(0)).is_none());
        assert!(WorldCommand::from_id(MenuRowId(20)).is_none());
    }

    /// The lists docs/quick-commands-observations.json records.
    #[test]
    fn the_observed_contexts_list_the_reference_rows_in_order() {
        use CommandsTargetKind as Kind;
        use WorldCommand as C;
        let base = [C::Chat, C::Magic, C::Abilities, C::Trust, C::Items];
        assert_eq!(commands_of(&context(Kind::None)), base);
        assert_eq!(
            commands_of(&context(Kind::SelfPc)),
            [base.as_slice(), &[C::Trade, C::Check]].concat()
        );
        assert_eq!(
            commands_of(&context(Kind::Mob)),
            [
                C::Attack,
                C::Magic,
                C::Abilities,
                C::Trust,
                C::Items,
                C::Check
            ]
        );
    }

    #[test]
    fn call_for_help_takes_the_place_of_disengage() {
        use WorldCommand as C;
        let engaged = CommandsContext {
            engaged: true,
            ..context(CommandsTargetKind::Mob)
        };
        let swapped = CommandsContext {
            call_for_help: true,
            ..engaged
        };
        let expected: Vec<_> = commands_of(&engaged)
            .into_iter()
            .map(|command| match command {
                C::Disengage => C::CallForHelp,
                other => other,
            })
            .collect();
        assert_eq!(commands_of(&swapped), expected);
        assert!(expected.contains(&C::CallForHelp));
        assert_eq!(
            C::CallForHelp.help(&swapped),
            Some(WorldCommandsHelp::CallForHelp)
        );
    }

    #[test]
    fn help_follows_the_target() {
        use CommandsTargetKind as Kind;
        let help = |command: WorldCommand, kind| command.help(&context(kind));
        assert_eq!(
            help(WorldCommand::Chat, Kind::None),
            Some(WorldCommandsHelp::Chat)
        );
        assert_eq!(
            help(WorldCommand::Chat, Kind::SelfPc),
            Some(WorldCommandsHelp::ChatTell)
        );
        assert_eq!(
            help(WorldCommand::Check, Kind::SelfPc),
            Some(WorldCommandsHelp::CheckEquipment)
        );
        assert_eq!(
            help(WorldCommand::Check, Kind::Mob),
            Some(WorldCommandsHelp::CheckStrength)
        );
        assert_eq!(help(WorldCommand::Open, Kind::Door), None);
    }

    #[test]
    fn rows_that_need_reach_are_disabled_with_a_note_out_of_range() {
        use CommandsTargetKind as Kind;
        let mut far = context(Kind::Pc);
        far.in_range = false;
        let rows = command_rows(&far);
        let trade = rows
            .iter()
            .find(|row| row.command == WorldCommand::Trade)
            .unwrap();
        assert!(!trade.enabled);
        assert_eq!(trade.note, Some(OUT_OF_RANGE));
        assert!(rows
            .iter()
            .filter(|row| row.command != WorldCommand::Trade)
            .all(|row| row.enabled && row.note.is_none()));

        let mut door = context(Kind::Door);
        door.in_range = false;
        assert_eq!(
            command_rows(&door),
            [CommandRow {
                command: WorldCommand::Open,
                enabled: false,
                note: Some(OUT_OF_RANGE),
            }]
        );
        assert!(command_rows(&context(Kind::Npc)).is_empty());
    }

    #[test]
    fn a_refused_dig_is_not_listed() {
        use CommandsTargetKind as Kind;
        use WorldCommand as C;
        let refused = |kind| CommandsContext {
            mounted: true,
            chocobo: true,
            dig_refused: true,
            ..context(kind)
        };
        assert_eq!(commands_of(&refused(Kind::SelfPc)), [C::Chat, C::Dismount]);
        assert_eq!(commands_of(&refused(Kind::Mob)), [C::Attack, C::Check]);
    }

    #[test]
    fn a_rider_has_short_lists_for_self_and_for_an_enemy() {
        use CommandsTargetKind as Kind;
        use WorldCommand as C;
        let riding = |kind, chocobo| CommandsContext {
            mounted: true,
            chocobo,
            ..context(kind)
        };
        for kind in [Kind::None, Kind::SelfPc] {
            assert_eq!(commands_of(&riding(kind, false)), [C::Chat, C::Dismount]);
            assert_eq!(
                commands_of(&riding(kind, true)),
                [C::Chat, C::Dig, C::Dismount]
            );
        }
        assert_eq!(
            commands_of(&riding(Kind::Mob, false)),
            [C::Attack, C::Check]
        );
        assert_eq!(
            commands_of(&riding(Kind::Mob, true)),
            [C::Attack, C::Dig, C::Check]
        );
        assert_eq!(
            C::Attack.help(&riding(Kind::Mob, true)),
            Some(WorldCommandsHelp::AttackMounted)
        );
        assert_eq!(
            C::Attack.help(&context(Kind::Mob)),
            Some(WorldCommandsHelp::Attack)
        );
        assert_eq!(
            commands_of(&riding(Kind::Pc, false)),
            [C::Chat, C::Dismount, C::Check]
        );
        assert_eq!(
            commands_of(&riding(Kind::Pc, true)),
            [C::Chat, C::Dig, C::Dismount, C::Check]
        );
        // Unobserved targets keep the rows they have on foot.
        assert_eq!(
            commands_of(&riding(Kind::Door, true)),
            commands_of(&context(Kind::Door))
        );
    }

    #[test]
    fn a_full_treasure_pool_adds_its_row_after_items_and_trade() {
        use CommandsTargetKind as Kind;
        use WorldCommand as C;
        let mut on_mob = context(Kind::Mob);
        on_mob.treasure = true;
        assert_eq!(
            commands_of(&on_mob),
            [
                C::Attack,
                C::Magic,
                C::Abilities,
                C::Trust,
                C::Items,
                C::Treasure,
                C::Check
            ]
        );
        let base = [C::Chat, C::Magic, C::Abilities, C::Trust, C::Items];
        for kind in [Kind::SelfPc, Kind::Pc] {
            let mut on_member = context(kind);
            on_member.treasure = true;
            assert_eq!(
                commands_of(&on_member),
                [base.as_slice(), &[C::Trade, C::Treasure, C::Check]].concat()
            );
        }
        let mut untargeted = context(Kind::None);
        untargeted.treasure = true;
        assert_eq!(
            commands_of(&untargeted),
            [base.as_slice(), &[C::Treasure]].concat()
        );
    }

    #[test]
    fn fishing_adds_its_row_before_check_or_last() {
        use CommandsTargetKind as Kind;
        use WorldCommand as C;
        let mut open_water = context(Kind::None);
        open_water.can_fish = true;
        assert_eq!(commands_of(&open_water).last(), Some(&C::Fish));
        let mut on_self = context(Kind::SelfPc);
        on_self.can_fish = true;
        let rows = commands_of(&on_self);
        assert_eq!(&rows[rows.len() - 2..], [C::Fish, C::Check]);
    }

    const OWNER: MenuProviderId = MenuProviderId("fixture");

    fn publish(
        providers: &mut MenuProviders,
        route: MenuRoute,
        page: MenuPageId,
        labels: &[(MenuRowId, &str)],
        surface: MenuSurface,
    ) {
        if providers.owner(route).is_none() {
            providers.register(route, OWNER).unwrap();
        }
        providers
            .publish_presented(
                route,
                OWNER,
                page,
                MenuPageContent {
                    title: "Commands".into(),
                    rows: labels
                        .iter()
                        .map(|(id, label)| MenuProviderRow {
                            note: None,
                            id: *id,
                            label: (*label).into(),
                            help: String::new(),
                            enabled: true,
                            action: MenuRowAction::Domain(MenuActionId(id.0)),
                        })
                        .collect(),
                    vertical: MenuVerticalPolicy::Wrap,
                    presentation: MenuPresentation {
                        surface,
                        ..default()
                    },
                },
            )
            .unwrap();
    }

    fn commands(providers: &mut MenuProviders, surface: MenuSurface) {
        let rows = WorldCommand::UNTARGETED.map(|row| (row.id(), row.label()));
        publish(
            providers,
            MenuRoute::WorldCommands,
            MenuPageId::ROOT,
            &rows,
            surface,
        );
    }

    fn stack(children: &[(MenuKind, usize)], root_cursor: usize) -> InputMode {
        let mut stack = kuluu_render_ui::input_mode::MenuStack::direct(ROOT);
        stack.current_mut().unwrap().cursor = root_cursor;
        for (kind, cursor) in children {
            stack.push(*kind);
            stack.current_mut().unwrap().cursor = *cursor;
        }
        InputMode::Menu(stack)
    }

    #[test]
    fn commands_alone_is_one_focused_pane_with_marks_on_chat_and_magic() {
        let mut providers = MenuProviders::default();
        commands(&mut providers, MenuSurface::FeatureOwned);
        let [Some(pane), None] = panes(&stack(&[], 1), Some(&providers), None).unwrap() else {
            panic!("one pane");
        };
        assert!(pane.focused);
        assert_eq!(pane.cursor, 1);
        let marks: Vec<_> = pane.rows.iter().map(|row| row.sideways).collect();
        assert_eq!(marks, [true, true, false, false, false]);
        let arrows: Vec<_> = WorldCommand::ALL
            .into_iter()
            .filter(|command| command.shows_side_arrow(false))
            .collect();
        assert_eq!(
            arrows,
            [
                WorldCommand::Chat,
                WorldCommand::Magic,
                WorldCommand::Disengage,
                WorldCommand::CallForHelp
            ]
        );
        assert!(!WorldCommand::Disengage.shows_side_arrow(true));
        assert!(WorldCommand::Magic.shows_side_arrow(true));
        assert!(pane
            .rows
            .iter()
            .all(|row| row.selection.is_some_and(|hit| !hit.inactive)));
    }

    #[test]
    fn a_child_list_opens_to_the_right_and_the_parent_stops_taking_presses() {
        let mut providers = MenuProviders::default();
        commands(&mut providers, MenuSurface::FeatureOwned);
        let modes = WorldChatMode::ALL.map(|mode| (mode.id(), mode.label()));
        publish(
            &mut providers,
            MenuRoute::WorldCommands,
            CHAT_MODES,
            &modes,
            MenuSurface::FeatureOwned,
        );
        let chat = MenuKind::Provided {
            route: MenuRoute::WorldCommands,
            page: CHAT_MODES,
        };
        let [Some(parent), Some(child)] =
            panes(&stack(&[(chat, 2)], 0), Some(&providers), None).unwrap()
        else {
            panic!("two panes");
        };
        assert!(!parent.focused);
        assert_eq!(parent.cursor, 0);
        assert!(parent
            .rows
            .iter()
            .all(|row| row.selection.is_some_and(|hit| hit.inactive)));
        assert!(child.focused);
        assert_eq!(child.cursor, 2);
        assert_eq!(child.rows.len(), 7);
    }

    /// The Chat selector shows each listed mode's name, colour and pearl
    /// after its label; an unlisted mode keeps its label alone.
    #[test]
    fn chat_modes_show_their_details() {
        let mut providers = MenuProviders::default();
        commands(&mut providers, MenuSurface::FeatureOwned);
        let modes = WorldChatMode::ALL.map(|mode| (mode.id(), mode.label()));
        publish(
            &mut providers,
            MenuRoute::WorldCommands,
            CHAT_MODES,
            &modes,
            MenuSurface::FeatureOwned,
        );
        let pearl = pearl_colour([7, 7, 7]);
        let details = ChatModeDetails(vec![
            (
                WorldChatMode::Linkshell1,
                ChatModeDetail {
                    text: "Surveyls".into(),
                    tint: chat_detail_tint::LINKSHELL,
                    pearl: Some(pearl),
                },
            ),
            (
                WorldChatMode::Tell,
                ChatModeDetail {
                    text: "Surveyfour".into(),
                    tint: chat_detail_tint::TELL,
                    pearl: None,
                },
            ),
            (
                WorldChatMode::Unity,
                ChatModeDetail {
                    text: "Pieuje".into(),
                    tint: chat_detail_tint::UNITY_INACTIVE,
                    pearl: None,
                },
            ),
        ]);
        let chat = MenuKind::Provided {
            route: MenuRoute::WorldCommands,
            page: CHAT_MODES,
        };
        let [_, Some(child)] =
            panes(&stack(&[(chat, 0)], 0), Some(&providers), Some(&details)).unwrap()
        else {
            panic!("two panes");
        };
        let ls1 = &child.rows[3];
        assert_eq!(ls1.label, "Linkshell");
        assert_eq!(ls1.note.as_deref(), Some("Surveyls"));
        assert_eq!(ls1.note_icon, Some(NoteIcon::Pearl(pearl)));
        let unity = &child.rows[5];
        assert_eq!(unity.note.as_deref(), Some("Pieuje"));
        assert_eq!(
            unity.note_tint,
            Some(chat_detail_tint::UNITY_INACTIVE.colour())
        );
        assert!(unity.enabled);
        assert_eq!(unity.note_icon, None);
        let tell = &child.rows[1];
        assert_eq!(tell.label, "Tell");
        assert_eq!(tell.note.as_deref(), Some("Surveyfour"));
        assert_eq!(tell.note_icon, Some(NoteIcon::Arrow));
        assert_eq!(child.rows[0].note, None);
    }

    /// The two reference pearls: colour bytes 77 F7 and 25 A5 and their
    /// highlight peaks in one reference frame
    /// (docs/chat-positive-paired-observations-20261130.json pearl_tint).
    /// Peaks are sampled pixels, so each channel may differ by a few levels.
    #[test]
    fn pearl_colours_follow_the_group_colour_levels() {
        const PEAK_TOLERANCE: i16 = 4;
        let pairs: [(_, [u8; 3]); 2] = [([7, 7, 7], [255, 216, 214]), ([5, 2, 5], [213, 120, 176])];
        for (levels, peak) in pairs {
            let drawn = pearl_colour(levels).to_srgba().to_u8_array();
            for channel in 0..3 {
                let delta = i16::from(drawn[channel]) - i16::from(peak[channel]);
                assert!(
                    delta.abs() <= PEAK_TOLERANCE,
                    "{levels:?} draws {drawn:?}, reference peak {peak:?}"
                );
            }
        }
    }

    #[test]
    fn ability_categories_take_the_place_of_commands() {
        let mut providers = MenuProviders::default();
        commands(&mut providers, MenuSurface::FeatureOwned);
        publish(
            &mut providers,
            MenuRoute::Abilities,
            ABILITY_CATEGORIES,
            &[
                (MenuRowId(1), "Job Abilities"),
                (MenuRowId(2), "Weapon Skills"),
            ],
            MenuSurface::FeatureOwned,
        );
        let abilities = MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: ABILITY_CATEGORIES,
        };
        let [Some(pane), None] =
            panes(&stack(&[(abilities, 1)], 2), Some(&providers), None).unwrap()
        else {
            panic!("one pane");
        };
        assert_eq!(pane.rows[0].label, "Job Abilities");
        assert_eq!(pane.cursor, 1);
    }

    /// A Pet Command waiting for its target parks the category page under the
    /// list; a Job Abil. or a spell waiting for its target parks nothing.
    #[test]
    fn a_pet_command_target_step_parks_the_category_page() {
        let mut providers = MenuProviders::default();
        commands(&mut providers, MenuSurface::FeatureOwned);
        publish(
            &mut providers,
            MenuRoute::Abilities,
            ABILITY_CATEGORIES,
            &[
                (MenuRowId(1), "Job Abilities"),
                (MenuRowId(2), "Pet Command"),
            ],
            MenuSurface::FeatureOwned,
        );
        let category = MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: ABILITY_CATEGORIES,
        };
        let list_of = |category: catalogue_menu::AbilityCategory| MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: category.page(),
        };
        let key = providers
            .projection(MenuRoute::Abilities, ABILITY_CATEGORIES)
            .unwrap()
            .key;
        let menu_of = |list| {
            let InputMode::Menu(menu) = stack(&[(category, 1), (list, 3)], 2) else {
                unreachable!()
            };
            menu
        };
        let menu = menu_of(list_of(catalogue_menu::AbilityCategory::Pet));
        let target_from = |route, menu: &kuluu_render_ui::input_mode::MenuStack| {
            let mut state = kuluu_render_ui::input_mode::SubTargetState::open(
                kuluu_render_ui::input_mode::SubTargetAction::Ability(1),
                0,
                InputMode::Menu(menu.clone()),
            );
            state.provider_origin = Some(kuluu_render_ui::input_mode::ProviderTargetOrigin {
                selection: crate::hud::menu_navigation::MenuRowSelection {
                    projection: crate::hud::menu_navigation::MenuProjectionKey { route, ..key },
                    row: MenuRowId(1),
                },
                self_id: 1,
                zone_generation: 0,
                confirm_to: None,
            });
            InputMode::SubTarget(state)
        };
        let target = |route| target_from(route, &menu);
        let parked = target(MenuRoute::Abilities)
            .ability_target_parent()
            .unwrap();
        let current = parked.current().unwrap();
        assert_eq!(current.kind, category);
        assert_eq!(current.cursor, 1);
        assert!(target(MenuRoute::Magic).ability_target_parent().is_none());
        let job = menu_of(list_of(catalogue_menu::AbilityCategory::Job));
        assert!(target_from(MenuRoute::Abilities, &job)
            .ability_target_parent()
            .is_none());
        assert!(InputMode::Menu(menu).ability_target_parent().is_none());
    }

    /// As in the reference, a monster skill waiting for
    /// its target keeps the category page; the job list on the same page does
    /// not.
    #[test]
    fn a_monster_skill_target_step_parks_the_category_page() {
        use kuluu_render_ui::input_mode::{ProviderTargetOrigin, SubTargetAction, SubTargetState};
        let mut providers = MenuProviders::default();
        commands(&mut providers, MenuSurface::FeatureOwned);
        publish(
            &mut providers,
            MenuRoute::Abilities,
            ABILITY_CATEGORIES,
            &[
                (MenuRowId(1), "Monster Traits"),
                (MenuRowId(2), "Monster Skills"),
            ],
            MenuSurface::FeatureOwned,
        );
        let category = MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: ABILITY_CATEGORIES,
        };
        let skills = MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: catalogue_menu::AbilityCategory::Weapon.page(),
        };
        let InputMode::Menu(menu) = stack(&[(category, 1), (skills, 0)], 0) else {
            unreachable!()
        };
        let key = providers
            .projection(MenuRoute::Abilities, ABILITY_CATEGORIES)
            .unwrap()
            .key;
        let target = |action| {
            let mut state = SubTargetState::open(action, 0, InputMode::Menu(menu.clone()));
            state.provider_origin = Some(ProviderTargetOrigin {
                selection: crate::hud::menu_navigation::MenuRowSelection {
                    projection: key,
                    row: MenuRowId(1),
                },
                self_id: 1,
                zone_generation: 0,
                confirm_to: None,
            });
            InputMode::SubTarget(state)
        };
        let parked = target(SubTargetAction::MonsterSkill(257))
            .ability_target_parent()
            .unwrap();
        let current = parked.current().unwrap();
        assert_eq!(current.kind, category);
        assert_eq!(current.cursor, 1);
        assert!(target(SubTargetAction::WeaponSkill(1))
            .ability_target_parent()
            .is_none());
    }

    /// A provider that publishes the generic surface keeps the generic menu.
    #[test]
    fn pages_of_another_surface_are_not_drawn() {
        let mut providers = MenuProviders::default();
        commands(&mut providers, MenuSurface::Generic);
        assert!(panes(&stack(&[], 0), Some(&providers), None).is_none());
        assert!(panes(&InputMode::World, Some(&providers), None).is_none());
    }
}
