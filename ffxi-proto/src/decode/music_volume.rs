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
