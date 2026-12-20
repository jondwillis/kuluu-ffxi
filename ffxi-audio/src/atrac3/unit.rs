//! Parsing of one ATRAC3 channel unit into gain data and 1024 spectral lines.
//!
//! Bitstream order: unit id, coded band count, gain control per coded band,
//! tonal components, then the non-tonal spectrum.

use super::bits::{BitReader, Huffman};
use super::tables::{
    scale_factor, CLC_BITS, HUFFMAN_LENGTHS, INV_MAX_QUANT, MAX_MANTISSA, PAIR_CLC, PAIR_VLC,
    SUBBAND_BOUNDS,
};
use super::{UnitError, BANDS, FRAME_LINES};

/// Six-bit id at the start of every channel unit.
pub(super) const UNIT_ID: u32 = 0x28;
const MAX_GAIN_POINTS: usize = 7;
const MAX_TONAL_COMPONENTS: usize = 64;

/// Gain control points of one QMF band for one frame.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct BandGain {
    pub(super) count: usize,
    /// `(level code, location code)` pairs; the gain is `2^(4 - level)` and the
    /// point starts at sample `location * 8` of the band.
    pub(super) points: [(u8, u8); MAX_GAIN_POINTS],
}

/// Huffman codes for quantiser selectors 1 to 7.
pub(super) struct Codebooks {
    tables: Vec<Huffman>,
}

impl Codebooks {
    pub(super) fn new() -> Self {
        Self {
            tables: HUFFMAN_LENGTHS
                .iter()
                .map(|l| Huffman::from_lengths(l))
                .collect(),
        }
    }
}

/// Decoded content of one channel unit.
pub(super) struct Unit {
    pub(super) gains: [BandGain; BANDS],
    pub(super) spectrum: [f32; FRAME_LINES],
    tonal: [f32; FRAME_LINES],
}

impl Unit {
    pub(super) fn new() -> Self {
        Self {
            gains: [BandGain::default(); BANDS],
            spectrum: [0.0; FRAME_LINES],
            tonal: [0.0; FRAME_LINES],
        }
    }

    /// Replaces the content with the unit encoded in `bytes`.
    pub(super) fn parse(&mut self, bytes: &[u8], books: &Codebooks) -> Result<(), UnitError> {
        let mut r = BitReader::new(bytes);
        if r.read(6)? != UNIT_ID {
            return Err(UnitError("sound unit id is not 0x28"));
        }
        let coded_bands = r.read(2)? as usize + 1;
        self.read_gains(&mut r, coded_bands)?;
        self.read_tonal(&mut r, coded_bands, books)?;
        self.read_spectrum(&mut r, books)?;
        for (line, tonal) in self.spectrum.iter_mut().zip(&self.tonal) {
            *line += tonal;
        }
        Ok(())
    }

    fn read_gains(&mut self, r: &mut BitReader<'_>, coded_bands: usize) -> Result<(), UnitError> {
        self.gains = [BandGain::default(); BANDS];
        for gain in &mut self.gains[..coded_bands] {
            gain.count = r.read(3)? as usize;
            for point in &mut gain.points[..gain.count] {
                let level = r.read(4)? as u8;
                let location = r.read(5)? as u8;
                *point = (level, location);
            }
        }
        Ok(())
    }

    /// Reads tonal components into `self.tonal`.
    ///
    /// Each component group flags the coded bands it covers. Every flagged band
    /// has four 64-line cells, and each cell holds up to seven short runs of
    /// coefficients that share one scale factor.
    fn read_tonal(
        &mut self,
        r: &mut BitReader<'_>,
        coded_bands: usize,
        books: &Codebooks,
    ) -> Result<(), UnitError> {
        self.tonal = [0.0; FRAME_LINES];
        let groups = r.read(5)?;
        if groups == 0 {
            return Ok(());
        }
        let mode_selector = r.read(2)?;
        if mode_selector == 2 {
            return Err(UnitError("invalid tonal coding mode selector 2"));
        }
        let mut components = 0usize;
        let mut mantissas = [0i32; 8];
        for _ in 0..groups {
            let mut band_flags = [false; BANDS];
            for flag in &mut band_flags[..coded_bands] {
                *flag = r.read_bit()? == 1;
            }
            let values_per_component = r.read(3)? as usize + 1;
            let selector = r.read(3)? as usize;
            if selector <= 1 {
                return Err(UnitError("invalid tonal quantiser selector"));
            }
            let constant_length = if mode_selector == 3 {
                r.read_bit()? == 1
            } else {
                mode_selector == 1
            };
            for cell in 0..coded_bands * 4 {
                if !band_flags[cell / 4] {
                    continue;
                }
                let count = r.read(3)?;
                for _ in 0..count {
                    components += 1;
                    if components > MAX_TONAL_COMPONENTS {
                        return Err(UnitError("too many tonal components"));
                    }
                    let scale = scale_factor(r.read(6)?) * INV_MAX_QUANT[selector];
                    let start = cell * 64 + r.read(6)? as usize;
                    let len = values_per_component.min(FRAME_LINES - start);
                    let values = &mut mantissas[..len];
                    read_mantissas(r, selector, constant_length, values, books)?;
                    for (line, &m) in self.tonal[start..start + len].iter_mut().zip(&*values) {
                        *line += m as f32 * scale;
                    }
                }
            }
        }
        Ok(())
    }

    /// Reads the non-tonal spectrum into `self.spectrum`, zeroing uncoded lines.
    fn read_spectrum(&mut self, r: &mut BitReader<'_>, books: &Codebooks) -> Result<(), UnitError> {
        let subbands = r.read(5)? as usize + 1;
        let constant_length = r.read_bit()? == 1;
        let mut selectors = [0usize; 32];
        for selector in &mut selectors[..subbands] {
            *selector = r.read(3)? as usize;
        }
        let mut scales = [0u32; 32];
        for (scale, &selector) in scales.iter_mut().zip(&selectors[..subbands]) {
            if selector != 0 {
                *scale = r.read(6)?;
            }
        }
        self.spectrum = [0.0; FRAME_LINES];
        let mut mantissas = [0i32; 128];
        for band in 0..subbands {
            let selector = selectors[band];
            if selector == 0 {
                continue;
            }
            let (start, end) = (SUBBAND_BOUNDS[band], SUBBAND_BOUNDS[band + 1]);
            let values = &mut mantissas[..end - start];
            read_mantissas(r, selector, constant_length, values, books)?;
            let scale = scale_factor(scales[band]) * INV_MAX_QUANT[selector];
            for (line, &m) in self.spectrum[start..end].iter_mut().zip(&*values) {
                *line = m as f32 * scale;
            }
        }
        Ok(())
    }
}

/// Reads quantised mantissas for one run of lines.
///
/// Selector 1 codes values in pairs; an odd trailing value stays zero.
/// Other selectors code one value each, as a signed fixed-width field or as a
/// Huffman symbol `s` that stands for `(s + 1) / 2` with sign `-` when `s` is even and non-zero.
fn read_mantissas(
    r: &mut BitReader<'_>,
    selector: usize,
    constant_length: bool,
    out: &mut [i32],
    books: &Codebooks,
) -> Result<(), UnitError> {
    out.fill(0);
    let book = &books.tables[selector - 1];
    if selector == 1 {
        for pair in out.as_chunks_mut::<2>().0 {
            let (a, b) = if constant_length {
                let code = r.read(4)? as usize;
                match (PAIR_CLC[code >> 2], PAIR_CLC[code & 3]) {
                    (Some(a), Some(b)) => (a, b),
                    _ => return Err(UnitError("invalid constant-length pair code")),
                }
            } else {
                PAIR_VLC[book.decode(r)?]
            };
            *pair = [a, b];
        }
        return Ok(());
    }
    for value in out.iter_mut() {
        *value = if constant_length {
            let value = r.read_signed(CLC_BITS[selector])?;
            if value.abs() > MAX_MANTISSA[selector] {
                return Err(UnitError("constant-length mantissa out of range"));
            }
            value
        } else {
            let symbol = book.decode(r)? as i32 + 1;
            let magnitude = symbol >> 1;
            if symbol & 1 == 1 {
                -magnitude
            } else {
                magnitude
            }
        };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn huffman_symbols_alternate_sign() {
        let books = Codebooks::new();
        // Selector 2 codes: 0 -> s0, 100 -> s1, 101 -> s2, 110 -> s3, 111 -> s4.
        let bytes = [0b0100_1011, 0b1011_1000];
        let mut r = BitReader::new(&bytes);
        let mut out = [9i32; 5];
        read_mantissas(&mut r, 2, false, &mut out, &books).unwrap();
        assert_eq!(out, [0, 1, -1, 2, -2]);
    }

    #[test]
    fn rejects_wrong_unit_id() {
        let mut unit = Unit::new();
        let books = Codebooks::new();
        assert!(unit.parse(&[0u8; 192], &books).is_err());
    }

    #[test]
    fn rejects_out_of_range_constant_length_codes() {
        let books = Codebooks::new();
        let mut out = [0i32; 2];
        // Selector 2 reads 3-bit codes; 0b100 is -4, outside +-2.
        let mut r = BitReader::new(&[0b1000_0000]);
        assert!(read_mantissas(&mut r, 2, true, &mut out[..1], &books).is_err());
        // Selector 1 pair code 0b0110 has the invalid half 0b10.
        let mut r = BitReader::new(&[0b0110_0000]);
        assert!(read_mantissas(&mut r, 1, true, &mut out, &books).is_err());
        let mut r = BitReader::new(&[0b0111_0000]);
        read_mantissas(&mut r, 1, true, &mut out, &books).unwrap();
        assert_eq!(out, [1, -1]);
    }

    #[test]
    fn empty_unit_gives_silence() {
        // id 0x28, one coded band, no gain points, no tonal groups,
        // one subband with selector 0.
        let mut bytes = [0u8; 16];
        bytes[0] = 0xA0;
        let mut unit = Unit::new();
        unit.parse(&bytes, &Codebooks::new()).unwrap();
        assert!(unit.spectrum.iter().all(|&v| v == 0.0));
        assert_eq!(unit.gains[0].count, 0);
    }
}
