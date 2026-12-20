//! Constant tables of the ATRAC3 codec.
//!
//! These tables were first recalled from FFmpeg's ATRAC3 decoder
//! (`libavcodec/atrac3data.h`, LGPL-2.1-or-later), not copied from its source.
//! Each table here was then checked against the pinned game binary.
//! `docs/atrac3-bgw-format-20261220.md` lists the binary address of each one.

/// Spectral subband boundaries over the 1024 coefficients of one frame.
pub(super) const SUBBAND_BOUNDS: [usize; 33] = [
    0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256, 288, 320,
    352, 384, 416, 448, 480, 512, 576, 640, 704, 768, 896, 1024,
];

/// Quantiser step for each selector: `1 / (MAX_MANTISSA + 0.5)`.
pub(super) const INV_MAX_QUANT: [f32; 8] = [
    0.0,
    1.0 / 1.5,
    1.0 / 2.5,
    1.0 / 3.5,
    1.0 / 4.5,
    1.0 / 7.5,
    1.0 / 15.5,
    1.0 / 31.5,
];

/// Bit width of a constant-length mantissa for each quantiser selector.
/// Selector 1 reads one 4-bit code per pair instead.
pub(super) const CLC_BITS: [u32; 8] = [0, 4, 3, 3, 4, 4, 5, 6];

/// Largest mantissa magnitude for each quantiser selector.
/// A constant-length code outside this range is a bitstream error.
pub(super) const MAX_MANTISSA: [i32; 8] = [0, 1, 2, 3, 4, 7, 15, 31];

/// Value of each 2-bit half of a selector-1 constant-length code.
/// The half `0b10` is not a valid value.
pub(super) const PAIR_CLC: [Option<i32>; 4] = [Some(0), Some(1), None, Some(-1)];

/// Pair values of the selector-1 Huffman symbols.
pub(super) const PAIR_VLC: [(i32, i32); 9] = [
    (0, 0),
    (0, 1),
    (0, -1),
    (1, 0),
    (-1, 0),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

/// Huffman code length of each symbol, per quantiser selector 1 to 7.
/// The codes are canonical: shorter codes first, then lower symbols.
pub(super) const HUFFMAN_LENGTHS: [&[u8]; 7] = [
    &[1, 3, 3, 4, 4, 5, 5, 5, 5],
    &[1, 3, 3, 3, 3],
    &[1, 3, 3, 4, 4, 4, 4],
    &[1, 3, 3, 4, 4, 5, 5, 5, 5],
    &[2, 3, 3, 4, 4, 4, 4, 5, 5, 6, 6, 6, 6, 4, 4],
    &[
        3, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 7, 7, 7, 7, 7, 7, 7, 7, 4, 4,
    ],
    &[
        3, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 7, 7, 7,
        7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8,
        8, 4, 4,
    ],
];

/// First half of the symmetric 48-tap QMF prototype filter.
pub(super) const QMF_HALF: [f64; 24] = [
    -0.000_014_619_07,
    -0.000_092_054_79,
    -0.000_056_157_569,
    0.000_301_172_69,
    0.000_242_251_9,
    -0.000_852_938_97,
    -0.000_520_557_4,
    0.002_034_016_9,
    0.000_783_338_91,
    -0.004_215_386_2,
    -0.000_756_149_88,
    0.007_840_294_4,
    -0.000_061_169_922,
    -0.013_441_62,
    0.002_462_682_1,
    0.021_736_089,
    -0.007_801_671,
    -0.034_090_221,
    0.018_809_49,
    0.054_326_009,
    -0.043_596_379,
    -0.099_384_367,
    0.132_079_09,
    0.464_241_59,
];

/// Scale of a 6-bit scale-factor index: `2^((index - 15) / 3)`.
pub(super) fn scale_factor(index: u32) -> f32 {
    ((index as f32 - 15.0) / 3.0).exp2()
}
