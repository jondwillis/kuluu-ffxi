pub mod action;
pub mod alter_ego;
pub mod anim;
pub mod archive;
pub mod augment_text;
pub mod autotranslate_names;
pub mod blue_magic_set_costs;
pub mod bone;
pub mod camera;
pub mod catalogue_icons;
pub mod catalogue_text;
pub mod change_map_regions;
pub mod chunk;
pub mod cib;
pub mod client_profile;
pub mod command_range;
pub mod command_text;
pub mod conquest_regions;
pub mod creation_actor;
pub mod creation_cues;
pub mod creation_model;
pub mod creation_movie;
pub mod d3m;
pub mod datid;
pub mod dmsg;
pub mod emote_list;
pub mod escutcheon_text;
pub mod event_dat;
pub mod event_locate;
pub mod extdata_detail;
pub mod extdata_tables;
pub mod file_ids;
pub mod fixed_light;
pub mod footstep;
pub mod ftable;
pub mod furnishing;
pub mod generator;
/// Sourced directly from ffxi-install rather than a crate dependency: an
/// ffxi-install crate dependency would drag its unconditional native deps
/// (unrar in particular, a C++ build via cc-rs) into every ffxi-dat consumer,
/// including the wasm32 target (kuluu-viewer-wasm -> kuluu-render ->
/// ffxi-actor/ffxi-dat), which has no C++ stdlib to link against.
pub mod install;
#[path = "../../ffxi-install/src/install_detect.rs"]
pub mod install_detect;
pub mod instinct;
pub mod item_dat;
pub mod job_points;
pub mod journal_metadata;
pub mod key_item;
pub mod key_item_text;
pub mod kind;
mod le_read;
pub mod main_dll;
pub mod map_image;
pub mod map_marker;
pub mod menu_layout;
pub mod menu_text;
pub mod mmb;
pub mod monipulator;
pub mod motion_prepare;
pub mod mzb;
pub mod name_words;
pub mod npc_names;
pub mod particle_gen;
pub mod phrase_dictionary;
pub mod pol1;
pub mod primer;
mod qualified_text;
pub mod race_names;
pub mod region_markers;
pub mod resource_dir;
pub mod roe_category;
pub mod roe_objective;
pub mod scheduler;
pub mod search_regions;
pub mod sep;
pub mod skel;
pub mod skel_anim;
pub mod skel_mesh;
pub mod sound_rail;
pub mod spell_catalog;
pub mod spell_info;
pub mod sprite_sheet;
pub mod sub_area;
pub mod support_desk;
pub mod sysmes;
pub mod text_roll;
pub mod texture;
pub mod trust_message;
pub mod ui_element;
pub mod vos2;
pub mod vtable;
pub mod weapon_trace;
pub mod weather;
pub mod weather_names;
pub mod xistring;
pub mod zone_dat;
pub mod zone_interaction;
pub mod zone_short_names;

pub use archive::{discover_overlays, excode_client_at, DatLocation, DatRoot};
pub use camera::CameraResource;
pub use chunk::{walk, walk_tree, Chunk, ChunkNode, ChunkWalker};
pub use client_profile::{ClientProfile, ItemBlockLayout};
pub use item_dat::ItemStatic;
pub use key_item::KeyItemTable;
pub use key_item_text::{KeyItemText, KeyItemTextTable};
pub use kind::ChunkKind;
pub use menu_text::MenuTextTable;
pub use npc_names::{
    compose_id, npc_list_file_id, split_id, NpcNameTable, NPC_LIST_FILE_ID_BASE,
    NPC_LIST_HIGH_FILE_ID_BASE,
};

use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum DatError {
    #[error("io error reading {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("FFXI_DAT_PATH environment variable not set")]
    EnvMissing,

    #[error("no FFXI install: {reason}")]
    NoInstall { reason: String },

    #[error("invalid table file {path}: expected size multiple of {stride}, got {len}")]
    InvalidTableSize {
        path: PathBuf,
        len: u64,
        stride: u64,
    },

    #[error("file_id {file_id} out of range (table has {table_len} entries)")]
    FileIdOutOfRange { file_id: u32, table_len: u32 },

    #[error("file_id {file_id} marked missing in VTABLE (app byte = 0)")]
    FileNotPresent { file_id: u32 },

    #[error("truncated chunk at offset {offset}: needed {needed} bytes, only {available} remain")]
    TruncatedChunk {
        offset: usize,
        needed: usize,
        available: usize,
    },

    #[error("MMB error: {0}")]
    Mmb(String),

    #[error("MZB error: {0}")]
    Mzb(String),

    #[error("Weather error: {0}")]
    Weather(String),

    #[error("RID error: {0}")]
    Rid(String),

    #[error("FFXiMain.dll marker {hint:#010x} not found")]
    DllMarkerNotFound { hint: u32 },

    /// A generator's StandardParticleSetup linked_data_type byte names a kind the reader does
    /// not recognise. The chunk is refused (nothing renders for it) and the caller reports this
    /// with the generator, the raw kind byte and the linked data id — never a guessed fallback.
    #[error("generator {name:?}: unknown linked_data_type {kind:#04x} (linked id {linked_id:?})")]
    UnknownLinkedDataType {
        name: [u8; 4],
        kind: u8,
        linked_id: [u8; 4],
    },
}

pub type Result<T> = std::result::Result<T, DatError>;

pub mod vehicle;
pub mod weighted_mesh;
pub mod word_mask;
pub mod zone_draw_order;

/// SHA256 resource identity; callers separately select accepted source hashes.
pub use qualified_text::digest as resource_sha256;
