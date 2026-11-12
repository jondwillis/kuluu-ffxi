//! The Commands pages: their rows, and how the quick Commands panel shows them.
//! Shared navigation owns every row interaction.

use super::catalogue_menu::{self, CataloguePageContext};
use super::menu_navigation::*;
use super::quick_commands::{PaneView, ProviderHit, RowView, PANES, PANE_ROWS};
use crate::catalogue_text::WorldCommandsHelp;
use crate::{InputMode, MenuKind};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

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
            Self::Linkshell1 => "Linkshell 1",
            Self::Linkshell2 => "Linkshell 2",
            Self::Unity => "Unity",
            Self::Shout => "Shout",
        }
    }
    pub fn for_channel(channel: crate::input_mode::ChatComposeChannel) -> Self {
        use crate::input_mode::ChatComposeChannel as Channel;
        match channel {
            Channel::Say => Self::Say,
            Channel::Party => Self::Party,
            Channel::Linkshell1 => Self::Linkshell1,
            Channel::Linkshell2 => Self::Linkshell2,
            Channel::Unity => Self::Unity,
            Channel::Shout => Self::Shout,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldCommand {
    Chat,
    Magic,
    Abilities,
    Trust,
    Items,
}
impl WorldCommand {
    pub const ALL: [Self; 5] = [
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
        }
    }
    pub fn help(self) -> WorldCommandsHelp {
        match self {
            Self::Chat => WorldCommandsHelp::Chat,
            Self::Magic => WorldCommandsHelp::Magic,
            Self::Abilities => WorldCommandsHelp::Abilities,
            Self::Trust => WorldCommandsHelp::Trust,
            Self::Items => WorldCommandsHelp::Items,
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

fn pane(projection: &MenuProjection, cursor: usize, focused: bool, sideways: &[MenuRowId]) -> PaneView {
    PaneView {
        header: None,
        rows: projection
            .rows
            .iter()
            .take(PANE_ROWS)
            .enumerate()
            .map(|(slot, row)| RowView {
                label: row.label.clone(),
                note: None,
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
/// alone, Commands with its chat modes or magic categories to the right, or
/// the ability categories in its place. `None` when another surface owns the
/// current page.
pub(super) fn panes(
    mode: &InputMode,
    providers: Option<&MenuProviders>,
) -> Option<[Option<PaneView>; PANES]> {
    let InputMode::Menu(stack) = mode else {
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
        Some(pane(
            projection,
            level.cursor,
            focused,
            &[WorldCommand::Chat.id(), WorldCommand::Magic.id()],
        ))
    };
    match current.kind {
        kind if kind == ROOT => Some([Some(parent(true)?), None]),
        MenuKind::Provided {
            route: MenuRoute::WorldCommands,
            page: CHAT_MODES,
        } => {
            let child = owned(MenuRoute::WorldCommands, CHAT_MODES)?;
            Some([
                Some(parent(false)?),
                Some(pane(child, current.cursor, true, &[WorldChatMode::Tell.id()])),
            ])
        }
        MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MAGIC_CATEGORIES,
        } => {
            let child = owned(MenuRoute::Magic, MAGIC_CATEGORIES)?;
            Some([
                Some(parent(false)?),
                Some(pane(child, current.cursor, true, &[])),
            ])
        }
        MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: ABILITY_CATEGORIES,
        } => {
            let child = owned(MenuRoute::Abilities, ABILITY_CATEGORIES)?;
            Some([Some(pane(child, current.cursor, true, &[])), None])
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_context_rows_have_distinct_stable_ids_and_descriptor_help() {
        let rows = WorldCommand::ALL.map(|row| (row.id(), row.label(), row.help()));
        assert_eq!(
            rows,
            [
                (MenuRowId(1), "Chat", WorldCommandsHelp::Chat),
                (MenuRowId(2), "Magic", WorldCommandsHelp::Magic),
                (MenuRowId(3), "Abilities", WorldCommandsHelp::Abilities),
                (MenuRowId(4), "Trust", WorldCommandsHelp::Trust),
                (MenuRowId(5), "Items", WorldCommandsHelp::Items),
            ]
        );
        assert!(WorldCommand::from_id(MenuRowId(0)).is_none());
        assert!(WorldCommand::from_id(MenuRowId(6)).is_none());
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
        let rows = WorldCommand::ALL.map(|row| (row.id(), row.label()));
        publish(
            providers,
            MenuRoute::WorldCommands,
            MenuPageId::ROOT,
            &rows,
            surface,
        );
    }

    fn stack(children: &[(MenuKind, usize)], root_cursor: usize) -> InputMode {
        let mut stack = crate::MenuStack::direct(ROOT);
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
        let [Some(pane), None] = panes(&stack(&[], 1), Some(&providers)).unwrap() else {
            panic!("one pane");
        };
        assert!(pane.focused);
        assert_eq!(pane.cursor, 1);
        let marks: Vec<_> = pane.rows.iter().map(|row| row.sideways).collect();
        assert_eq!(marks, [true, true, false, false, false]);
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
            panes(&stack(&[(chat, 2)], 0), Some(&providers)).unwrap()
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

    #[test]
    fn ability_categories_take_the_place_of_commands() {
        let mut providers = MenuProviders::default();
        commands(&mut providers, MenuSurface::FeatureOwned);
        publish(
            &mut providers,
            MenuRoute::Abilities,
            ABILITY_CATEGORIES,
            &[(MenuRowId(1), "Job Abilities"), (MenuRowId(2), "Weapon Skills")],
            MenuSurface::FeatureOwned,
        );
        let abilities = MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: ABILITY_CATEGORIES,
        };
        let [Some(pane), None] = panes(&stack(&[(abilities, 1)], 2), Some(&providers)).unwrap()
        else {
            panic!("one pane");
        };
        assert_eq!(pane.rows[0].label, "Job Abilities");
        assert_eq!(pane.cursor, 1);
    }

    /// A provider that publishes the generic surface keeps the generic menu.
    #[test]
    fn pages_of_another_surface_are_not_drawn() {
        let mut providers = MenuProviders::default();
        commands(&mut providers, MenuSurface::Generic);
        assert!(panes(&stack(&[], 0), Some(&providers)).is_none());
        assert!(panes(&InputMode::World, Some(&providers)).is_none());
    }
}
