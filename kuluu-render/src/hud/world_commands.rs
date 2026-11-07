//! Untargeted Commands and contextual category surfaces. Shared navigation owns every row interaction.

use super::catalogue_layout::{CatalogueChatAnchor, CataloguePanel};
use super::catalogue_menu::{
    self, CatalogueArtAccess, CataloguePageContext, CursorArt, CursorFrame, Row,
};
use super::menu_navigation::*;
use crate::catalogue_art::{
    CatalogueBody, CatalogueBodyStyle, CatalogueCaption, CatalogueChatCaption, CatalogueChatStatus,
    CatalogueContextCaption, PreparedCatalogueElement,
};
use crate::catalogue_panel_gate::{CataloguePanelImageDependencies, CataloguePanelRequest};
use crate::catalogue_text::WorldCommandsHelp;
use crate::ui_element_atlas::UiElementQuad;
use crate::{InputMode, MenuKind};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::ui_widgets::Button;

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
    fn empty_caption(self) -> CatalogueChatCaption {
        match self {
            Self::Say => CatalogueChatCaption::Say,
            Self::Tell => CatalogueChatCaption::Tell,
            Self::Party => CatalogueChatCaption::Party,
            Self::Linkshell1 => CatalogueChatCaption::Linkshell1Unavailable,
            Self::Linkshell2 => CatalogueChatCaption::Linkshell2Unavailable,
            Self::Unity => CatalogueChatCaption::UnityUnavailable,
            Self::Shout => CatalogueChatCaption::Shout,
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
    fn caption(self) -> CatalogueCaption {
        match self {
            Self::Chat => CatalogueCaption::Chat,
            Self::Magic => CatalogueCaption::Magic,
            Self::Abilities => CatalogueCaption::Abilities,
            Self::Trust => CatalogueCaption::Trust,
            Self::Items => CatalogueCaption::Items,
        }
    }
}

/// Registration capability only. Missing CPU artwork uses the readable generic provider surface.
#[derive(Resource)]
pub struct WorldCommandsPresentationAvailable;
pub struct WorldCommandsPresentationPlugin;
impl Plugin for WorldCommandsPresentationPlugin {
    fn build(&self, app: &mut App) {
        catalogue_menu::install_core(app);
        app.insert_resource(WorldCommandsPresentationAvailable)
            .add_systems(Update, paint.after(MenuNavigationSet::Presentation));
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct WorldCommandsRight(pub MenuRowSelection);

#[derive(SystemParam)]
pub struct WorldCommandsArtAccess<'w> {
    catalogue: CatalogueArtAccess<'w>,
    cursor: Option<Res<'w, CursorArt>>,
    anchor: Option<Res<'w, CatalogueChatAnchor>>,
    presenter: Option<Res<'w, WorldCommandsPresentationAvailable>>,
}
struct PreparedChatModes {
    body: PreparedCatalogueElement,
    captions: Vec<PreparedCatalogueElement>,
    indicator: PreparedCatalogueElement,
    statuses: Vec<PreparedCatalogueElement>,
}

struct PreparedCommands {
    body: PreparedCatalogueElement,
    captions: Vec<PreparedCatalogueElement>,
    pointer: Vec<Vec<UiElementQuad>>,
    generation: u64,
    cursor_epoch: u64,
    anchor: u64,
    top: f32,
}
impl WorldCommandsArtAccess<'_> {
    pub fn ready(&self) -> bool {
        self.resolve().is_some()
    }
    pub fn chat_ready(&self) -> bool {
        self.resolve_chat().is_some()
    }
    fn resolve_chat(&self) -> Option<PreparedChatModes> {
        self.resolve()?;
        let identity = self.catalogue.identity()?;
        let art = self.catalogue.art.as_deref()?;
        let images = self.catalogue.images.as_deref()?;
        let body = art
            .body(
                CatalogueBody::ChatModes,
                Some(CatalogueBodyStyle::Highlighted),
                identity.appearance.body_profile,
            )
            .ok()?
            .clone();
        let captions = WorldChatMode::ALL
            .into_iter()
            .map(|row| art.chat_caption(row.empty_caption()).cloned())
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        let indicator = art.chat_tell_indicator().ok()?.clone();
        let statuses = [
            CatalogueChatStatus::NoLinkshell1,
            CatalogueChatStatus::NoLinkshell2,
            CatalogueChatStatus::NoUnity,
        ]
        .into_iter()
        .map(|status| art.chat_status(status).cloned())
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
        if std::iter::once(&body)
            .chain(captions.iter())
            .chain(std::iter::once(&indicator))
            .chain(statuses.iter())
            .flat_map(|element| element.parts())
            .any(|part| !images.contains(part.prepared.image.id()))
        {
            return None;
        }
        Some(PreparedChatModes {
            body,
            captions,
            indicator,
            statuses,
        })
    }
    /// Checks complete CPU artwork, cursor images, anchor geometry, and presenter registration.
    /// GPU warmup remains the complete-surface gate's responsibility.
    pub fn context_ready(&self, context: CataloguePageContext) -> bool {
        self.resolve_context(context).is_some()
    }
    fn resolve_context(&self, context: CataloguePageContext) -> Option<PreparedContext> {
        use CatalogueContextCaption as Caption;
        self.presenter.as_ref()?;
        let identity = self.catalogue.identity()?;
        let art = self.catalogue.art.as_deref()?;
        let images = self.catalogue.images.as_deref()?;
        let anchor = self.anchor.as_deref()?;
        let rect = context.category_rect(anchor.geometry?)?;
        let (body, captions): (_, &[Caption]) = match context {
            CataloguePageContext::WorldMagicCategories => (
                CatalogueBody::ContextMagicCategories,
                &[
                    Caption::WhiteMagic,
                    Caption::BlackMagic,
                    Caption::Songs,
                    Caption::Ninjutsu,
                    Caption::Summoning,
                    Caption::BlueMagic,
                    Caption::Geomancy,
                ],
            ),
            CataloguePageContext::WorldAbilityCategories => (
                CatalogueBody::ContextAbilityCategories,
                &[
                    Caption::JobAbilities,
                    Caption::WeaponSkills,
                    Caption::RangedAttack,
                    Caption::Mount,
                    Caption::PetCommand,
                ],
            ),
            _ => return None,
        };
        let body = art
            .body(
                body,
                Some(CatalogueBodyStyle::Highlighted),
                identity.appearance.body_profile,
            )
            .ok()?
            .clone();
        let captions = captions
            .iter()
            .map(|caption| art.context_caption(*caption).cloned())
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        let overlay = (context == CataloguePageContext::WorldAbilityCategories)
            .then(|| art.context_ability_overlay().cloned())
            .transpose()
            .ok()?;
        if std::iter::once(&body)
            .chain(captions.iter())
            .chain(overlay.iter())
            .flat_map(|element| element.parts())
            .any(|part| !images.contains(part.prepared.image.id()))
        {
            return None;
        }
        let cursor = self.cursor.as_deref()?;
        let pointer = cursor.frames.as_ref()?.clone();
        if pointer.is_empty()
            || pointer.iter().any(|frame| {
                frame.is_empty() || catalogue_menu::pointer_first_corner(frame).is_none()
            })
            || pointer
                .iter()
                .flatten()
                .any(|quad| !images.contains(quad.image.id()))
        {
            return None;
        }
        if context == CataloguePageContext::WorldMagicCategories {
            self.resolve()?;
        }
        Some(PreparedContext {
            body,
            captions,
            overlay,
            rect,
            pointer,
            generation: identity.generation,
            cursor_epoch: cursor.epoch,
            anchor: anchor.revision,
        })
    }
    pub fn generation(&self) -> Option<u64> {
        self.catalogue.art.as_deref().map(|art| art.generation())
    }
    fn resolve(&self) -> Option<PreparedCommands> {
        self.presenter.as_ref()?;
        let identity = self.catalogue.identity()?;
        let art = self.catalogue.art.as_deref()?;
        let images = self.catalogue.images.as_deref()?;
        let anchor = self.anchor.as_deref()?;
        let geometry = anchor.geometry?;
        if !geometry.viewport.is_finite()
            || !geometry.viewport.cmpgt(Vec2::ZERO).all()
            || !geometry.collapsed_bottom.is_finite()
            || geometry.exposed_top.is_some_and(|top| !top.is_finite())
        {
            return None;
        }
        let body = art
            .body(
                CatalogueBody::QuickCommands,
                Some(CatalogueBodyStyle::Standard),
                identity.appearance.body_profile,
            )
            .ok()?
            .clone();
        let captions = WorldCommand::ALL
            .into_iter()
            .map(|row| art.quick_caption(row.caption()).cloned())
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        if std::iter::once(&body)
            .chain(captions.iter())
            .flat_map(|element| element.parts())
            .any(|part| !images.contains(part.prepared.image.id()))
        {
            return None;
        }
        let cursor = self.cursor.as_deref()?;
        let pointer = cursor.frames.as_ref()?.clone();
        if pointer.is_empty()
            || pointer.iter().any(|frame| {
                frame.is_empty() || catalogue_menu::pointer_first_corner(frame).is_none()
            })
            || pointer
                .iter()
                .flatten()
                .any(|quad| !images.contains(quad.image.id()))
        {
            return None;
        }
        Some(PreparedCommands {
            body,
            captions,
            pointer,
            generation: identity.generation,
            cursor_epoch: cursor.epoch,
            anchor: anchor.revision,
            top: (geometry.exposed_top.unwrap_or(geometry.collapsed_bottom) - 88.0).max(16.0),
        })
    }
}

struct PreparedContext {
    body: PreparedCatalogueElement,
    captions: Vec<PreparedCatalogueElement>,
    overlay: Option<PreparedCatalogueElement>,
    rect: Rect,
    pointer: Vec<Vec<UiElementQuad>>,
    generation: u64,
    cursor_epoch: u64,
    anchor: u64,
}
#[derive(Component)]
struct Surface {
    key: MenuProjectionKey,
    cursor: usize,
    focused: bool,
    parent: Option<(MenuProjectionKey, usize)>,
    art: u64,
    cursor_epoch: u64,
    anchor: u64,
}
fn paint(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    providers: Option<Res<MenuProviders>>,
    access: WorldCommandsArtAccess,
    surfaces: Query<(Entity, &Surface)>,
    time: Option<Res<Time>>,
    mut frames: Query<(&CursorFrame, &mut Visibility)>,
) {
    let frame_index = time.as_deref().map_or(0, |time| {
        (time.elapsed_secs() / super::list_view::POINTER_FRAME_SECS) as usize
            % super::list_view::POINTER_FRAMES
    });
    for (frame, mut visibility) in &mut frames {
        *visibility = if frame.0 == frame_index {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    if let Some(ContextSelection {
        context,
        projection,
        cursor,
        parent,
    }) = context_selection(mode.as_deref(), providers.as_deref())
    {
        paint_context(
            &mut commands,
            &access,
            &surfaces,
            context,
            projection,
            cursor,
            parent,
        );
        return;
    }
    let prepared = (|| {
        let InputMode::Menu(stack) = mode.as_deref()? else {
            return None;
        };
        let root_level = stack.levels.iter().find(|level| {
            level.kind
                == MenuKind::Provided {
                    route: MenuRoute::WorldCommands,
                    page: MenuPageId::ROOT,
                }
        })?;
        let current = stack.current()?;
        let focused = current.kind == root_level.kind;
        let chat_active = current.kind
            == MenuKind::Provided {
                route: MenuRoute::WorldCommands,
                page: CHAT_MODES,
            };
        if !(focused || chat_active) {
            return None;
        }
        let providers = providers.as_deref()?;
        let root_projection = providers.projection(MenuRoute::WorldCommands, MenuPageId::ROOT)?;
        if root_projection.presentation.surface != MenuSurface::FeatureOwned {
            return None;
        }
        let art = access.resolve()?;
        let (key, cursor, chat) = if chat_active {
            let projection = providers.projection(MenuRoute::WorldCommands, CHAT_MODES)?;
            if projection.presentation.surface != MenuSurface::FeatureOwned {
                return None;
            }
            (
                projection.key,
                current.cursor.min(6),
                Some(access.resolve_chat()?),
            )
        } else {
            (root_projection.key, root_level.cursor.min(4), None)
        };
        Some((
            key,
            cursor,
            root_projection.key,
            root_level.cursor.min(4),
            focused,
            art,
            chat,
        ))
    })();
    let Some((key, cursor, root_key, root_cursor, focused, art, chat)) = prepared else {
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    };
    if surfaces.iter().any(|(_, surface)| {
        surface.key == key
            && surface.cursor == cursor
            && surface.focused == focused
            && surface.parent == Some((root_key, root_cursor))
            && surface.art == art.generation
            && surface.cursor_epoch == art.cursor_epoch
            && surface.anchor == art.anchor
    }) {
        return;
    }
    for (entity, _) in &surfaces {
        commands.entity(entity).despawn();
    }
    let mut required = Vec::new();
    let mut pointer_roots = Vec::new();
    let mut root = commands.spawn((
        crate::components::InGameEntity,
        CataloguePanel,
        Pickable::IGNORE,
        Surface {
            key,
            cursor,
            focused,
            parent: Some((root_key, root_cursor)),
            art: art.generation,
            cursor_epoch: art.cursor_epoch,
            anchor: art.anchor,
        },
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(16.0),
            top: Val::Px(art.top),
            width: Val::Px(112.0),
            height: Val::Px(88.0),
            ..default()
        },
        GlobalZIndex(super::style::WINDOW_Z),
    ));
    root.with_children(|panel| {
        catalogue_menu::spawn_prepared(panel, &art.body, Vec2::ZERO, 0x80808080, &mut required);
        for (slot, (row, caption)) in WorldCommand::ALL.into_iter().zip(&art.captions).enumerate() {
            panel
                .spawn((
                    Button,
                    Row {
                        sort: false,
                        inactive: !focused,
                        slot,
                        selection: MenuRowSelection {
                            projection: root_key,
                            row: row.id(),
                        },
                    },
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        top: Val::Px(4.0 + slot as f32 * 16.0),
                        width: Val::Px(112.0),
                        height: Val::Px(16.0),
                        ..default()
                    },
                ))
                .with_children(|hit| {
                    catalogue_menu::spawn_prepared(
                        hit,
                        caption,
                        Vec2::new(21.0, 1.0)
                            - if slot == root_cursor {
                                Vec2::ONE
                            } else {
                                Vec2::ZERO
                            },
                        if slot == root_cursor {
                            0x80805020
                        } else {
                            0x80808080
                        },
                        &mut required,
                    )
                });
        }
        let mut pointer_corner = focused.then_some(Vec2::new(-11.0, 3.0 + cursor as f32 * 16.0));
        if let Some(chat) = chat {
            let chat_origin = Vec2::new(114.0, -32.0);
            panel
                .spawn((
                    Pickable::IGNORE,
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(chat_origin.x),
                        top: Val::Px(chat_origin.y),
                        width: Val::Px(252.0),
                        height: Val::Px(120.0),
                        ..default()
                    },
                ))
                .with_children(|child| {
                    catalogue_menu::spawn_prepared(
                        child,
                        &chat.body,
                        Vec2::ZERO,
                        0x80808080,
                        &mut required,
                    );
                    catalogue_menu::spawn_prepared(
                        child,
                        &chat.indicator,
                        Vec2::ZERO,
                        0x80808080,
                        &mut required,
                    );
                    for status in &chat.statuses {
                        catalogue_menu::spawn_prepared(
                            child,
                            status,
                            Vec2::ZERO,
                            0x80808080,
                            &mut required,
                        );
                    }
                    for (slot, (mode, caption)) in WorldChatMode::ALL
                        .into_iter()
                        .zip(&chat.captions)
                        .enumerate()
                    {
                        let selected = slot == cursor;
                        let shift = if selected {
                            if (3..=5).contains(&slot) {
                                Vec2::ONE
                            } else {
                                -Vec2::ONE
                            }
                        } else {
                            Vec2::ZERO
                        };
                        let x = if mode == WorldChatMode::Shout {
                            13.0
                        } else {
                            5.0
                        };
                        child
                            .spawn((
                                Button,
                                Row {
                                    sort: false,
                                    inactive: false,
                                    slot,
                                    selection: MenuRowSelection {
                                        projection: key,
                                        row: mode.id(),
                                    },
                                },
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: Val::Px(0.0),
                                    top: Val::Px(4.0 + slot as f32 * 16.0),
                                    width: Val::Px(252.0),
                                    height: Val::Px(16.0),
                                    ..default()
                                },
                            ))
                            .with_children(|hit| {
                                catalogue_menu::spawn_prepared(
                                    hit,
                                    caption,
                                    Vec2::new(x, 1.0) + shift,
                                    if selected { 0x80805020 } else { 0x80808080 },
                                    &mut required,
                                )
                            });
                    }
                });
            pointer_corner = Some(
                chat_origin
                    + Vec2::new(
                        if cursor == 6 { -19.0 } else { -27.0 },
                        3.0 + cursor as f32 * 16.0,
                    ),
            );
        }
        if let Some(target) = pointer_corner {
            catalogue_menu::spawn_cursor_frames(panel, &art.pointer, target, &mut pointer_roots);
        }
    });
    root.insert(CataloguePanelRequest {
        required_quads: required,
    });
    if !pointer_roots.is_empty() {
        root.insert(CataloguePanelImageDependencies {
            subtrees: pointer_roots,
        });
    }
}

struct ContextSelection<'a> {
    context: CataloguePageContext,
    projection: &'a MenuProjection,
    cursor: usize,
    parent: Option<(MenuProjectionKey, usize)>,
}

fn context_selection<'a>(
    mode: Option<&InputMode>,
    providers: Option<&'a MenuProviders>,
) -> Option<ContextSelection<'a>> {
    let InputMode::Menu(stack) = mode? else {
        return None;
    };
    let level = stack.current()?;
    let (context, route, page) = match level.kind {
        MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MAGIC_CATEGORIES,
        } => (
            CataloguePageContext::WorldMagicCategories,
            MenuRoute::Magic,
            MAGIC_CATEGORIES,
        ),
        MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: ABILITY_CATEGORIES,
        } => (
            CataloguePageContext::WorldAbilityCategories,
            MenuRoute::Abilities,
            ABILITY_CATEGORIES,
        ),
        _ => return None,
    };
    let providers = providers?;
    let projection = providers.projection(route, page)?;
    let parent = if context == CataloguePageContext::WorldMagicCategories {
        let root = stack.levels.iter().find(|level| {
            level.kind
                == MenuKind::Provided {
                    route: MenuRoute::WorldCommands,
                    page: MenuPageId::ROOT,
                }
        })?;
        let parent = providers.projection(MenuRoute::WorldCommands, MenuPageId::ROOT)?;
        if parent.presentation.surface != MenuSurface::FeatureOwned {
            return None;
        }
        Some((parent.key, root.cursor.min(4)))
    } else {
        None
    };
    Some(ContextSelection {
        context,
        projection,
        cursor: level.cursor,
        parent,
    })
}

fn paint_context(
    commands: &mut Commands,
    access: &WorldCommandsArtAccess,
    surfaces: &Query<(Entity, &Surface)>,
    context: CataloguePageContext,
    projection: &MenuProjection,
    cursor: usize,
    parent: Option<(MenuProjectionKey, usize)>,
) {
    let prepared = if projection.presentation.surface == MenuSurface::FeatureOwned {
        access.resolve_context(context)
    } else {
        None
    };
    let Some(art) = prepared else {
        for (entity, _) in surfaces {
            commands.entity(entity).despawn();
        }
        return;
    };
    let cursor = cursor.min(projection.rows.len().saturating_sub(1));
    if surfaces.iter().any(|(_, surface)| {
        surface.key == projection.key
            && surface.cursor == cursor
            && surface.parent == parent
            && surface.art == art.generation
            && surface.cursor_epoch == art.cursor_epoch
            && surface.anchor == art.anchor
    }) {
        return;
    }
    for (entity, _) in surfaces {
        commands.entity(entity).despawn();
    }
    let mut required = Vec::new();
    let mut pointers = Vec::new();
    let mut root = commands.spawn((
        crate::components::InGameEntity,
        CataloguePanel,
        Pickable::IGNORE,
        Surface {
            key: projection.key,
            cursor,
            focused: false,
            parent,
            art: art.generation,
            cursor_epoch: art.cursor_epoch,
            anchor: art.anchor,
        },
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(art.rect.min.x),
            top: Val::Px(art.rect.min.y),
            width: Val::Px(art.rect.width()),
            height: Val::Px(art.rect.height()),
            ..default()
        },
        GlobalZIndex(super::style::WINDOW_Z),
    ));
    root.with_children(|panel| {
        if let Some((key, cursor)) = parent {
            let parent_art = access
                .resolve()
                .expect("context readiness includes the retained parent");
            panel
                .spawn((
                    Pickable::IGNORE,
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(16.0 - art.rect.min.x),
                        top: Val::Px(parent_art.top - art.rect.min.y),
                        width: Val::Px(112.0),
                        height: Val::Px(88.0),
                        ..default()
                    },
                ))
                .with_children(|parent| {
                    catalogue_menu::spawn_prepared(
                        parent,
                        &parent_art.body,
                        Vec2::ZERO,
                        0x80808080,
                        &mut required,
                    );
                    for (slot, (row, caption)) in WorldCommand::ALL
                        .into_iter()
                        .zip(&parent_art.captions)
                        .enumerate()
                    {
                        parent
                            .spawn((
                                Button,
                                Row {
                                    sort: false,
                                    inactive: true,
                                    slot,
                                    selection: MenuRowSelection {
                                        projection: key,
                                        row: row.id(),
                                    },
                                },
                                Node {
                                    position_type: PositionType::Absolute,
                                    top: Val::Px(4.0 + slot as f32 * 16.0),
                                    width: Val::Px(112.0),
                                    height: Val::Px(16.0),
                                    ..default()
                                },
                            ))
                            .with_children(|hit| {
                                catalogue_menu::spawn_prepared(
                                    hit,
                                    caption,
                                    Vec2::new(21.0, 1.0)
                                        - if slot == cursor {
                                            Vec2::ONE
                                        } else {
                                            Vec2::ZERO
                                        },
                                    if slot == cursor {
                                        0x80805020
                                    } else {
                                        0x80808080
                                    },
                                    &mut required,
                                )
                            });
                    }
                });
        }
        catalogue_menu::spawn_prepared(panel, &art.body, Vec2::ZERO, 0x80808080, &mut required);
        let magic = context == CataloguePageContext::WorldMagicCategories;
        let slots: &[usize] = if magic {
            &[0, 1, 2, 3, 4, 5, 6]
        } else {
            &[0, 1, 2, 4, 3]
        };
        let caption_origin = if magic {
            Vec2::new(21.0, 5.0)
        } else {
            Vec2::new(16.0, 6.0)
        };
        for &slot in slots {
            let Some(row) = projection.rows.get(slot) else {
                continue;
            };
            let caption = &art.captions[slot];
            let (shift, tint) = catalogue_menu::caption_status(slot == cursor, row.enabled);
            panel
                .spawn((
                    Button,
                    Row {
                        sort: false,
                        inactive: false,
                        slot,
                        selection: MenuRowSelection {
                            projection: projection.key,
                            row: row.id,
                        },
                    },
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Px(4.0 + slot as f32 * 16.0),
                        width: Val::Px(112.0),
                        height: Val::Px(16.0),
                        ..default()
                    },
                ))
                .with_children(|hit| {
                    catalogue_menu::spawn_prepared(
                        hit,
                        caption,
                        caption_origin - Vec2::new(0.0, 4.0) + shift,
                        tint,
                        &mut required,
                    )
                });
        }
        if let Some(overlay) = &art.overlay {
            catalogue_menu::spawn_prepared(panel, overlay, Vec2::ZERO, 0x80808080, &mut required);
        }
        catalogue_menu::spawn_cursor_frames(
            panel,
            &art.pointer,
            caption_origin + Vec2::new(-32.0, -2.0 + cursor as f32 * 16.0),
            &mut pointers,
        );
    });
    root.insert((
        CataloguePanelRequest {
            required_quads: required,
        },
        CataloguePanelImageDependencies { subtrees: pointers },
    ));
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
}
