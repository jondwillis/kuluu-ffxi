/// Pins a decoder's hand-written body offset to LSB's own `offsetof`, which
/// ffxi-proto/build.rs walks out of vendor/server/src/map/packets/s2c/*.h into
/// [`crate::s2c_layout`]. `$upstream_field` names the member upstream calls it,
/// so a vendor bump that moves a field fails the build saying which one.
macro_rules! pin_s2c_offset {
    ($ours:expr, $upstream:expr, $upstream_field:literal) => {
        const _: () = assert!(
            $ours == $upstream,
            concat!(
                "LSB moved ",
                $upstream_field,
                ": the decoder offset is stale"
            )
        );
    };
}

pub mod animation;

mod death_menu;
pub use death_menu::*;
mod trade;
pub use trade::*;

mod ballista;
pub use ballista::*;

mod conquest;
pub use conquest::*;
mod besieged;
pub use besieged::*;
mod campaign;
pub use campaign::*;
mod colonization;
pub use colonization::*;

mod quest_log;
pub use quest_log::*;

mod synthesis;
pub use synthesis::*;

mod widescan;
pub use widescan::*;

mod entity;
pub use entity::*;
mod entity_vis;
pub use entity_vis::*;
mod geo_indi;
pub use geo_indi::*;
mod login;
pub use login::*;
mod enter_zone;
pub use enter_zone::*;
mod status;
pub use status::*;
mod emote;
pub use emote::*;
mod fishing;
pub use fishing::*;
mod messages;
pub use messages::*;
mod map_schedulor;
pub use map_schedulor::*;
mod magic_schedulor;
pub use magic_schedulor::*;
mod schedulor;
pub use schedulor::*;
mod dig;
pub use dig::*;
mod weather;
pub use weather::*;
mod key_items;
pub use key_items::*;
mod roe;
pub use roe::*;
mod movement;
pub use movement::*;
mod party;
pub use party::*;
mod inventory;
pub use inventory::*;
mod delivery;
pub use delivery::*;
mod music_volume;
pub use music_volume::*;
mod abilities;
pub use abilities::*;
mod equip_inspect;
pub use equip_inspect::*;
mod inspect_message;
pub use inspect_message::*;
mod bazaar;
pub use bazaar::*;
mod objective_utility;
pub use objective_utility::*;
mod treasure;
pub use treasure::*;
mod map_group;
pub use map_group::*;
mod auction;
pub use auction::*;
mod chocobo_racing;
pub use chocobo_racing::*;
mod chocobo;
pub use chocobo::*;
mod assist;
pub use assist::*;
mod pending;
pub use pending::*;

#[derive(Debug, thiserror::Error)]
pub enum DecodeError {
    #[error("expected at least {0} bytes, have {1}")]
    Truncated(usize, usize),
    #[error("unrecognized discriminant 0x{0:02x}")]
    UnknownDiscriminant(u8),
}
