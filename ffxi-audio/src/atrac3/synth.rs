//! Time-domain synthesis: per-band IMDCT, windowed overlap-add with gain
//! compensation, and the three-stage QMF synthesis tree.

use std::f32::consts::PI;

use super::tables::QMF_HALF;
use super::unit::BandGain;
use super::{BANDS, BAND_LINES, FRAME_LINES};

const BLOCK: usize = 2 * BAND_LINES;
const FFT_SIZE: usize = BAND_LINES / 2;
const QMF_TAPS: usize = 48;
const QMF_HISTORY: usize = QMF_TAPS - 2;

/// Scale from 16-bit sample units to the `[-1, 1]` output range.
const OUTPUT_SCALE: f32 = 1.0 / 32768.0;

#[derive(Clone, Copy)]
struct Complex {
    re: f32,
    im: f32,
}

impl Complex {
    fn from_angle(angle: f32) -> Self {
        Self {
            re: angle.cos(),
            im: angle.sin(),
        }
    }

    fn mul(self, o: Self) -> Self {
        Self {
            re: self.re * o.re - self.im * o.im,
            im: self.re * o.im + self.im * o.re,
        }
    }
}

/// Precomputed transform tables shared by all channels of a stream.
pub(super) struct Tables {
    fft_twiddle: Vec<Complex>,
    bit_reverse: Vec<usize>,
    pre_twiddle: Vec<Complex>,
    post_twiddle: Vec<Complex>,
    window: [f32; BLOCK],
    /// Even and odd taps of the symmetric 48-tap prototype filter, doubled.
    qmf_even: [f32; QMF_TAPS / 2],
    qmf_odd: [f32; QMF_TAPS / 2],
}

impl Tables {
    pub(super) fn new() -> Self {
        let m = BAND_LINES as f32;
        let fft_twiddle = (0..FFT_SIZE / 2)
            .map(|k| Complex::from_angle(-2.0 * PI * k as f32 / FFT_SIZE as f32))
            .collect();
        let bits = FFT_SIZE.trailing_zeros();
        let bit_reverse = (0..FFT_SIZE)
            .map(|i| i.reverse_bits() >> (usize::BITS - bits))
            .collect();
        let pre_twiddle = (0..FFT_SIZE)
            .map(|n| Complex::from_angle(-PI * (n as f32 + 0.25) / m))
            .collect();
        let post_twiddle = (0..FFT_SIZE)
            .map(|q| Complex::from_angle(-PI * q as f32 / m))
            .collect();
        let mut qmf_window = [0.0; QMF_TAPS];
        for (i, &c) in QMF_HALF.iter().enumerate() {
            qmf_window[i] = (2.0 * c) as f32;
            qmf_window[QMF_TAPS - 1 - i] = (2.0 * c) as f32;
        }
        let qmf_even = std::array::from_fn(|t| qmf_window[2 * t]);
        let qmf_odd = std::array::from_fn(|t| qmf_window[2 * t + 1]);
        Self {
            fft_twiddle,
            bit_reverse,
            pre_twiddle,
            post_twiddle,
            window: synthesis_window(),
            qmf_even,
            qmf_odd,
        }
    }

    /// Inverse MDCT of 256 lines into 512 samples:
    /// `y[n] = sum_k x[k] cos(pi / 256 * (n + 0.5 + 128) * (k + 0.5))`.
    ///
    /// The 256-point DCT-IV `u` is computed with one 128-point complex FFT,
    /// and `y` is `u` read through its odd symmetries.
    fn imdct(&self, input: &[f32], out: &mut [f32; BLOCK]) {
        let m = BAND_LINES;
        let mut buf = [Complex { re: 0.0, im: 0.0 }; FFT_SIZE];
        for (n, slot) in buf.iter_mut().enumerate() {
            let c = Complex {
                re: input[2 * n],
                im: input[m - 1 - 2 * n],
            };
            *slot = c.mul(self.pre_twiddle[n]);
        }
        self.fft(&mut buf);
        let mut u = [0.0f32; BAND_LINES];
        for (q, &v) in buf.iter().enumerate() {
            let z = v.mul(self.post_twiddle[q]);
            u[2 * q] = z.re;
            u[m - 1 - 2 * q] = -z.im;
        }
        let half = m / 2;
        out[..half].copy_from_slice(&u[half..]);
        for n in half..3 * half {
            out[n] = -u[3 * half - 1 - n];
        }
        for n in 3 * half..2 * m {
            out[n] = -u[n - 3 * half];
        }
    }

    /// In-place radix-2 forward FFT of `FFT_SIZE` points.
    fn fft(&self, data: &mut [Complex; FFT_SIZE]) {
        for (i, &j) in self.bit_reverse.iter().enumerate() {
            if i < j {
                data.swap(i, j);
            }
        }
        let mut size = 2;
        while size <= FFT_SIZE {
            let step = FFT_SIZE / size;
            for start in (0..FFT_SIZE).step_by(size) {
                for k in 0..size / 2 {
                    let w = self.fft_twiddle[k * step];
                    let a = data[start + k];
                    let b = data[start + k + size / 2].mul(w);
                    data[start + k] = Complex {
                        re: a.re + b.re,
                        im: a.im + b.im,
                    };
                    data[start + k + size / 2] = Complex {
                        re: a.re - b.re,
                        im: a.im - b.im,
                    };
                }
            }
            size *= 2;
        }
    }
}

/// Synthesis window matched to the encoder's raised-sine analysis window.
///
/// With analysis window `a[i] = (1 + sin(((i + 0.5) / 256 - 0.5) * pi)) / 2`,
/// the synthesis window is `a[i] / (a[i]^2 + a[255 - i]^2)`, mirrored to 512
/// samples, so overlapping halves reconstruct the input.
fn synthesis_window() -> [f32; BLOCK] {
    let analysis =
        |i: usize| (1.0 + (((i as f64 + 0.5) / 256.0 - 0.5) * std::f64::consts::PI).sin()) / 2.0;
    let mut window = [0.0; BLOCK];
    for i in 0..BAND_LINES {
        let (a, b) = (analysis(i), analysis(BAND_LINES - 1 - i));
        let w = (a / (a * a + b * b)) as f32;
        window[i] = w;
        window[BLOCK - 1 - i] = w;
    }
    window
}

/// Synthesis state of one channel.
pub(super) struct ChannelSynth {
    overlap: [[f32; BAND_LINES]; BANDS],
    previous_gains: [BandGain; BANDS],
    qmf_history: [[f32; QMF_HISTORY]; 3],
}

impl ChannelSynth {
    pub(super) fn new() -> Self {
        Self {
            overlap: [[0.0; BAND_LINES]; BANDS],
            previous_gains: [BandGain::default(); BANDS],
            qmf_history: [[0.0; QMF_HISTORY]; 3],
        }
    }

    /// Turns one frame of spectrum and gain data into 1024 samples.
    pub(super) fn synthesize(
        &mut self,
        tables: &Tables,
        spectrum: &[f32; FRAME_LINES],
        gains: &[BandGain; BANDS],
        out: &mut [f32; FRAME_LINES],
    ) {
        let mut lines = [0.0f32; BAND_LINES];
        let mut block = [0.0f32; BLOCK];
        for band in 0..BANDS {
            lines.copy_from_slice(&spectrum[band * BAND_LINES..(band + 1) * BAND_LINES]);
            // Odd QMF bands are spectrally inverted.
            if band % 2 == 1 {
                lines.reverse();
            }
            tables.imdct(&lines, &mut block);
            for (s, w) in block.iter_mut().zip(&tables.window) {
                *s *= w * OUTPUT_SCALE;
            }
            let band_out = &mut out[band * BAND_LINES..(band + 1) * BAND_LINES];
            compensate_gain(
                &block[..BAND_LINES],
                &self.overlap[band],
                &self.previous_gains[band],
                &gains[band],
                band_out,
            );
            self.overlap[band].copy_from_slice(&block[BAND_LINES..]);
        }
        self.previous_gains = *gains;
        self.qmf_tree(tables, out);
    }

    /// Joins the four bands into one full-band signal.
    ///
    /// Bands 0 and 1 form the low half and bands 3 and 2 the high half; the
    /// second pair is swapped because the high half is spectrally inverted.
    fn qmf_tree(&mut self, tables: &Tables, out: &mut [f32; FRAME_LINES]) {
        let mut low = [0.0f32; 2 * BAND_LINES];
        let mut high = [0.0f32; 2 * BAND_LINES];
        let (b0, rest) = out.split_at(BAND_LINES);
        let (b1, rest) = rest.split_at(BAND_LINES);
        let (b2, b3) = rest.split_at(BAND_LINES);
        qmf_merge(tables, b0, b1, &mut self.qmf_history[0], &mut low);
        qmf_merge(tables, b3, b2, &mut self.qmf_history[1], &mut high);
        qmf_merge(tables, &low, &high, &mut self.qmf_history[2], out);
    }
}

/// Overlap-adds one band and undoes the encoder's gain modulation.
///
/// `now` holds the gain points that apply to this output block; they arrived
/// with the previous frame. `next` arrived with this frame; its first level
/// rescales the new IMDCT half to the level the overlap part expects.
/// Between points the gain moves to the next level over 8 samples.
fn compensate_gain(
    fresh: &[f32],
    overlap: &[f32; BAND_LINES],
    now: &BandGain,
    next: &BandGain,
    out: &mut [f32],
) {
    let level_gain = |level: u8| (4.0 - f32::from(level)).exp2();
    let fresh_gain = if next.count > 0 {
        level_gain(next.points[0].0)
    } else {
        1.0
    };
    let mut i = 0;
    for p in 0..now.count {
        let (level, location) = now.points[p];
        let target = if p + 1 < now.count {
            now.points[p + 1].0
        } else {
            4
        };
        let step = ((f32::from(level) - f32::from(target)) / 8.0).exp2();
        let mut gain = level_gain(level);
        let start = usize::from(location) * 8;
        while i < start {
            out[i] = (fresh[i] * fresh_gain + overlap[i]) * gain;
            i += 1;
        }
        while i < start + 8 {
            out[i] = (fresh[i] * fresh_gain + overlap[i]) * gain;
            gain *= step;
            i += 1;
        }
    }
    while i < BAND_LINES {
        out[i] = fresh[i] * fresh_gain + overlap[i];
        i += 1;
    }
}

/// Two-band QMF synthesis of `low` and `high` (same length) into `out`
/// (twice the length).
///
/// The filter runs over the interleaved sequence `l0 + h0, l0 - h0, l1 + h1, ...`.
/// Its even taps see only the sums and its odd taps only the differences, so
/// both are kept as separate runs; `history` holds the last 23 of each.
fn qmf_merge(
    tables: &Tables,
    low: &[f32],
    high: &[f32],
    history: &mut [f32; QMF_HISTORY],
    out: &mut [f32],
) {
    const KEEP: usize = QMF_HISTORY / 2;
    let n = low.len();
    let mut sums = Vec::with_capacity(KEEP + n);
    let mut diffs = Vec::with_capacity(KEEP + n);
    sums.extend_from_slice(&history[..KEEP]);
    diffs.extend_from_slice(&history[KEEP..]);
    for (&l, &h) in low.iter().zip(high) {
        sums.push(l + h);
        diffs.push(l - h);
    }
    // Tap-major order keeps the inner loops independent so they vectorise.
    let mut odd = vec![0.0f32; n];
    let mut even = vec![0.0f32; n];
    for t in 0..QMF_TAPS / 2 {
        let (wo, we) = (tables.qmf_odd[t], tables.qmf_even[t]);
        for ((o, e), (d, s)) in odd
            .iter_mut()
            .zip(even.iter_mut())
            .zip(diffs[t..t + n].iter().zip(&sums[t..t + n]))
        {
            *o += d * wo;
            *e += s * we;
        }
    }
    for ((pair, &o), &e) in out.as_chunks_mut::<2>().0.iter_mut().zip(&odd).zip(&even) {
        *pair = [o, e];
    }
    history[..KEEP].copy_from_slice(&sums[n..]);
    history[KEEP..].copy_from_slice(&diffs[n..]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_imdct_matches_direct_sum() {
        let tables = Tables::new();
        let input: Vec<f32> = (0..BAND_LINES)
            .map(|k| ((k * 37 % 101) as f32 - 50.0) / 50.0)
            .collect();
        let mut fast = [0.0f32; BLOCK];
        tables.imdct(&input, &mut fast);
        for (n, &got) in fast.iter().enumerate() {
            let want: f64 = input
                .iter()
                .enumerate()
                .map(|(k, &x)| {
                    let arg =
                        std::f64::consts::PI / 256.0 * (n as f64 + 0.5 + 128.0) * (k as f64 + 0.5);
                    f64::from(x) * arg.cos()
                })
                .sum();
            assert!(
                (f64::from(got) - want).abs() < 1e-3,
                "n={n} got={got} want={want}"
            );
        }
    }

    #[test]
    fn window_halves_reconstruct() {
        let w = synthesis_window();
        for i in 0..BAND_LINES {
            let a = |i: usize| (1.0 + (((i as f32 + 0.5) / 256.0 - 0.5) * PI).sin()) / 2.0;
            let sum = a(i) * w[i] + a(BAND_LINES - 1 - i) * w[BAND_LINES - 1 - i];
            assert!((sum - 1.0).abs() < 1e-5);
        }
    }
}
