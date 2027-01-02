//! Ordinary root catalogues preserve shared navigation and the existing action sender.

use super::ability_groups::{
    build_rows, group_of_page, group_page, recast_counters, row_ability, unavailable_secs,
    AbilityRow, JOB_ABILITY_KIND,
};
use super::menu_row_memory::{MenuRowMemory, MenuRowMemoryPlugin, RememberedMenu};
use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use super::*;
use crate::view_native::AppPhase;
use bevy::ecs::change_detection::Tick;
use ffxi_dat::command_text::CommandOrdinal;
use ffxi_dat::spell_catalog::SpellId;
use kuluu_render::catalogue_text::{
    CatalogueCategoryHelp, CatalogueHeaderLiteral, OriginalCatalogueText,
};
use kuluu_render::command_text::OriginalCommandText;
use kuluu_render::hud::catalogue_layout::CatalogueChatAnchor;
use kuluu_render::hud::catalogue_menu::{
    AbilityCategory, CatalogueArtAccess, CatalogueArtIdentity, CatalogueCommandMetadataId,
    CatalogueCounter, CatalogueCursorReady, CatalogueModels, CatalogueOptions, CataloguePage,
    CataloguePageContext, CataloguePhase, CataloguePresentationAvailable, CatalogueSortRequested,
    CatalogueSortView, MagicCategory,
};
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuRowSelection,
    MenuSurface, MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::hud::world_commands::WorldCommandsSurface;
use kuluu_render::spell_catalog::OriginalSpellCatalog;
use kuluu_snapshot::{SceneSnapshot, Stage, MONSTROSITY_JOB};

mod ability_list_request;
mod input;
mod model;
mod monster;
mod plugin;
mod publish_ability;
mod publish_magic;
mod refusals;

pub(super) use ability_list_request::typed_line_asks;
pub(super) use input::*;
pub(super) use model::*;
pub(super) use monster::learned_skills as learned_monster_skills;
pub(super) use plugin::*;
use publish_ability::*;
use publish_magic::*;

#[cfg(test)]
mod tests;
