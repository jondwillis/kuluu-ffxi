// vendor/server/src/common/earth_time.h — `vanadiel_epoch{ 1009810800s }`,
// the Unix time all Vana'diel-relative timestamps are measured from
// (0x00A LOGIN GameTime = vanadiel_timestamp(), status-icon timers).
pub const VANA_EPOCH_UNIX: u64 = 1_009_810_800;

const DAY_MUSIC_START_HOUR: u64 = 6;
const DAY_MUSIC_END_HOUR: u64 = 18;

/// Whether a zone plays its night song: the day song holds the Vana'diel hours 6 to 17
/// (research/XIClient/src/XIClient/source/Game/GameManager.cpp GameManager::NormalMusicPlay).
pub fn is_night_music_hour(vana_hour: u64) -> bool {
    !(DAY_MUSIC_START_HOUR..DAY_MUSIC_END_HOUR).contains(&vana_hour)
}
