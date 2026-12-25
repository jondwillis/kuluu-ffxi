//! The information icon in front of a chat line the Term Filter replaced: an
//! owned blue disc with a white "i". The reference draws a round blue "i" there
//! (docs/term-filter-paired-observations-implement-0e8f-w66-20261224.json);
//! the shade and proportions are not measured. It is laid out in a line like
//! an element icon ([`crate::hud::icon_cell`]).

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_a_blue_disc_with_a_white_i() {
        let (size, rgba) = info_pixels(MASK_PX_PER_EM);
        let at = |x: f32, y: f32| {
            let (x, y) = ((x * size.x as f32) as u32, (y * size.y as f32) as u32);
            let i = ((y * size.x + x) * 4) as usize;
            [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
        };
        assert_eq!(at(0.01, 0.01)[3], 0);
        assert_eq!(at(0.3, 0.5), DISC);
        assert_eq!(at(0.5, 0.6), LETTER);
    }
}
