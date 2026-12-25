use super::*;

/// s2c 0x060 GP_SERV_COMMAND_MUSICVOLUME PacketData
/// (vendor/server/src/map/packets/s2c/0x060_musicvolume.h): change the playing track's volume.
/// The reference reads `time` as a fade length in 60 Hz frames and `volume` as the level to
/// reach (docs/music-fade-paired-observations-survey-131d-w45-20261205.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MusicVolume {
    pub fade_frames: u16,
    pub volume: u16,
}

impl MusicVolume {
    pub const FADE_FRAMES_OFFSET: usize = 0;
    pub const VOLUME_OFFSET: usize = 2;
    pub const SIZE: usize = 4;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let u16_at = |at| u16::from_le_bytes([body[at], body[at + 1]]);
        Ok(Self {
            fade_frames: u16_at(Self::FADE_FRAMES_OFFSET),
            volume: u16_at(Self::VOLUME_OFFSET),
        })
    }
}

#[cfg(test)]
mod music_volume_tests {
    use super::*;

    #[test]
    fn music_volume_reads_the_fade_time_then_the_volume() {
        let body = [0x78, 0x00, 0x20, 0x00];
        let music = MusicVolume::decode(&body).unwrap();
        assert_eq!(music.fade_frames, 120);
        assert_eq!(music.volume, 32);
        assert!(MusicVolume::decode(&body[..3]).is_err());
    }
}
