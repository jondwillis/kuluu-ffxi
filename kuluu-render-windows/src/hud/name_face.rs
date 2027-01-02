//! The widths of the reference name face, for rules that depend on a drawn name width.

/// Advances of the reference name face, `font    fontshp ` in `ROM/119/51.DAT` of game
/// 30261102_0, for ' ' to '~': each glyph's width less one.
const NAME_ADVANCES: [u8; 95] = [
    3, 5, 7, 9, 9, 9, 9, 4, 5, 5, 9, 7, 5, 7, 3, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 4, 5, 7, 7, 7, 8,
    8, 8, 8, 8, 8, 8, 8, 8, 8, 5, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 6, 8, 6, 7, 7,
    4, 7, 8, 8, 8, 8, 6, 8, 8, 4, 7, 8, 5, 8, 8, 8, 8, 8, 6, 8, 5, 8, 8, 8, 8, 8, 8, 7, 3, 7, 9,
];

/// The advance of `glyph` in the reference name face; the widest for a glyph the table lacks.
pub(super) fn name_advance(glyph: char) -> f32 {
    let advance = u32::from(glyph)
        .checked_sub(u32::from(' '))
        .and_then(|index| NAME_ADVANCES.get(index as usize));
    f32::from(advance.copied().unwrap_or(9))
}
