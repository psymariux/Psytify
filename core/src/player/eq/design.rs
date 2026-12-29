//! Filter design of the graphic equalizer: peaking biquads (RBJ Audio EQ Cookbook) in double precision, and
//! the correction of the interaction between neighbouring bands, as in the accurate cascade graphic equalizer
//! (Välimäki and Liski, IEEE Signal Processing Letters, 2017). In a plain cascade each bell also raises its
//! neighbours, so three sliders at +6 dB play as +9: here the gain of every filter is solved by least squares
//! against the response the sliders ask for, at the band centres and halfway between them.

use std::f64::consts::PI;

use super::{BAND_FREQUENCIES, BANDS};

/// Bandwidth of each bell. A little wider than an octave-wide graphic EQ usually has: with the interaction
/// solved, wide bells give a smooth line between the centres instead of ten bumps.
pub(super) const Q: f64 = 1.2;
/// Centres and the points halfway between them.
const POINTS: usize = 2 * BANDS - 1;
/// How much the halfway points count against the centres, which are what the sliders say.
const BETWEEN_WEIGHT: f64 = 0.35;
/// The widest gain a single filter may take to reach the curve.
const FILTER_MAX_DB: f64 = 20.0;
/// The most the limiter is asked to take back on the loudest peaks; a larger boost lowers the input first.
const LIMITER_ROOM_DB: f64 = 3.0;

/// Coefficients of a biquad filter, already normalised (a0 = 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Coefficients {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

impl Coefficients {
    /// A filter that does not change the signal.
    pub const IDENTITY: Self = Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0 };

    /// Gain bell of `gain_db` around `frequency`. Above the Nyquist frequency, or at zero gain, it is neutral.
    pub fn peaking(frequency: f64, gain_db: f64, sample_rate: f64) -> Self {
        if frequency >= sample_rate / 2.0 || gain_db.abs() < 1e-3 {
            return Self::IDENTITY;
        }
        let amplitude = 10f64.powf(gain_db / 40.0);
        let (sin, cos) = (2.0 * PI * frequency / sample_rate).sin_cos();
        let alpha = sin / (2.0 * Q);
        let a0 = 1.0 + alpha / amplitude;
        Self {
            b0: (1.0 + alpha * amplitude) / a0,
            b1: -2.0 * cos / a0,
            b2: (1.0 - alpha * amplitude) / a0,
            a1: -2.0 * cos / a0,
            a2: (1.0 - alpha / amplitude) / a0,
        }
    }

    /// Second-order section of a low-pass, or with `high` of a high-pass, at `frequency`; neutral when the
    /// frequency is out of what the rate can carry.
    pub fn pass(frequency: f64, q: f64, high: bool, sample_rate: f64) -> Self {
        if frequency >= sample_rate * 0.49 {
            return Self::IDENTITY;
        }
        let (sin, cos) = (2.0 * PI * frequency / sample_rate).sin_cos();
        let alpha = sin / (2.0 * q);
        let a0 = 1.0 + alpha;
        let edge = if high { 1.0 + cos } else { 1.0 - cos } / (2.0 * a0);
        let middle = if high { -2.0 } else { 2.0 } * edge;
        Self { b0: edge, b1: middle, b2: edge, a1: -2.0 * cos / a0, a2: (1.0 - alpha) / a0 }
    }

    /// Magnitude of the response at `frequency`.
    pub fn magnitude(&self, frequency: f64, sample_rate: f64) -> f64 {
        let omega = 2.0 * PI * frequency / sample_rate;
        let (s1, c1) = omega.sin_cos();
        let (s2, c2) = (2.0 * omega).sin_cos();
        let num = (self.b0 + self.b1 * c1 + self.b2 * c2).hypot(self.b1 * s1 + self.b2 * s2);
        let den = (1.0 + self.a1 * c1 + self.a2 * c2).hypot(self.a1 * s1 + self.a2 * s2);
        num / den
    }
}

/// Memory of a filter, in the transposed direct form II: in double precision it stays clean even for the
/// bells at 31 Hz, where single precision adds noise.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct State {
    s1: f64,
    s2: f64,
}

impl State {
    pub fn apply(&mut self, c: &Coefficients, x: f64) -> f64 {
        let y = c.b0 * x + self.s1;
        self.s1 = flush(c.b1 * x - c.a1 * y + self.s2);
        self.s2 = flush(c.b2 * x - c.a2 * y);
        y
    }
}

/// A tail that has faded away is zero: numbers this small slow the processor down.
fn flush(value: f64) -> f64 {
    if value.abs() < 1e-25 { 0.0 } else { value }
}

pub(super) fn filters(gains: &[f64; BANDS], sample_rate: f64) -> [Coefficients; BANDS] {
    std::array::from_fn(|band| {
        Coefficients::peaking(f64::from(BAND_FREQUENCIES[band]), gains[band], sample_rate)
    })
}

/// Gain of the whole cascade at `frequency`, in dB.
pub(super) fn response_db(filters: &[Coefficients; BANDS], frequency: f64, sample_rate: f64) -> f64 {
    20.0 * filters.iter().map(|c| c.magnitude(frequency, sample_rate)).product::<f64>().max(1e-9).log10()
}

/// The gain of each filter that makes the cascade follow the sliders.
pub(super) fn solve(sliders: &[f32; BANDS], sample_rate: f64) -> [f64; BANDS] {
    let mut gains = [0.0; BANDS];
    if sliders.iter().all(|g| *g == 0.0) {
        return gains;
    }
    // Bands the source cannot carry are left out of the system.
    let count = BAND_FREQUENCIES.iter().filter(|f| f64::from(**f) < sample_rate / 2.0).count();
    let points: [(f64, f64, f64); POINTS] = std::array::from_fn(|i| {
        let (low, high) = (i / 2, i.div_ceil(2));
        let frequency = (f64::from(BAND_FREQUENCIES[low]) * f64::from(BAND_FREQUENCIES[high])).sqrt();
        let target = f64::from(sliders[low] + sliders[high]) / 2.0;
        let weight = if frequency >= sample_rate / 2.0 {
            0.0
        } else if low == high {
            1.0
        } else {
            BETWEEN_WEIGHT
        };
        (frequency, target, weight)
    });
    // Each round measures the bells at the gains found by the one before, since their shape changes with them.
    let mut prototype: [f64; BANDS] = std::array::from_fn(|band| f64::from(sliders[band]));
    for _ in 0..4 {
        let shape: [[f64; BANDS]; POINTS] = {
            let probes: [f64; BANDS] =
                std::array::from_fn(|b| if prototype[b].abs() < 1.0 { 1.0 } else { prototype[b] });
            let bells = filters(&probes, sample_rate);
            std::array::from_fn(|point| {
                std::array::from_fn(|band| {
                    20.0 * bells[band].magnitude(points[point].0, sample_rate).max(1e-9).log10()
                        / probes[band]
                })
            })
        };
        // Normal equations of the weighted least squares, with a touch of damping to keep them solvable.
        let mut matrix = [[0.0; BANDS]; BANDS];
        let mut rhs = [0.0; BANDS];
        for (row, (_, target, weight)) in shape.iter().zip(&points) {
            for i in 0..count {
                rhs[i] += weight * row[i] * target;
                for j in 0..count {
                    matrix[i][j] += weight * row[i] * row[j];
                }
            }
        }
        for (i, row) in matrix.iter_mut().enumerate() {
            row[i] += if i < count { 1e-4 } else { 1.0 };
        }
        gains = eliminate(matrix, rhs).map(|g| g.clamp(-FILTER_MAX_DB, FILTER_MAX_DB));
        prototype = gains;
    }
    gains
}

/// Gaussian elimination with partial pivoting.
fn eliminate(mut matrix: [[f64; BANDS]; BANDS], mut rhs: [f64; BANDS]) -> [f64; BANDS] {
    for column in 0..BANDS {
        let pivot = (column..BANDS)
            .max_by(|a, b| matrix[*a][column].abs().total_cmp(&matrix[*b][column].abs()))
            .unwrap_or(column);
        matrix.swap(column, pivot);
        rhs.swap(column, pivot);
        if matrix[column][column].abs() < 1e-12 {
            continue;
        }
        let (top, top_rhs) = (matrix[column], rhs[column]);
        for row in column + 1..BANDS {
            let factor = matrix[row][column] / top[column];
            for (cell, above) in matrix[row].iter_mut().zip(&top).skip(column) {
                *cell -= factor * above;
            }
            rhs[row] -= factor * top_rhs;
        }
    }
    let mut out = [0.0; BANDS];
    for row in (0..BANDS).rev() {
        let known: f64 = (row + 1..BANDS).map(|k| matrix[row][k] * out[k]).sum();
        if matrix[row][row].abs() >= 1e-12 {
            out[row] = (rhs[row] - known) / matrix[row][row];
        }
    }
    out
}

/// How much to lower the input before the filters, in dB (never positive). It gives back the loudness the
/// curve adds, so that switching the equalizer on does not only make everything louder, and leaves to the
/// limiter no more than [`LIMITER_ROOM_DB`] on the largest peaks.
pub(super) fn preamp_db(filters: &[Coefficients; BANDS], sample_rate: f64) -> f64 {
    let nyquist = sample_rate / 2.0;
    let (mut peak, mut power, mut points) = (0.0f64, 0.0f64, 0u32);
    let mut frequency = 20.0;
    while frequency < nyquist.min(20_000.0) {
        let db = response_db(filters, frequency, sample_rate);
        peak = peak.max(db);
        // Equal weight per octave, over the range where the ear judges how loud music is.
        if (60.0..=12_000.0).contains(&frequency) {
            power += 10f64.powf(db / 10.0);
            points += 1;
        }
        frequency *= 2f64.powf(1.0 / 12.0);
    }
    let loudness = 10.0 * (power / f64::from(points.max(1))).max(1e-9).log10();
    -(peak - LIMITER_ROOM_DB).max(loudness).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::eq::PRESETS;

    const RATES: [f64; 3] = [44_100.0, 48_000.0, 96_000.0];

    #[test]
    fn every_style_plays_at_the_gains_of_its_sliders() {
        for rate in RATES {
            for (name, sliders) in PRESETS {
                let cascade = filters(&solve(&sliders, rate), rate);
                for (band, wanted) in sliders.iter().enumerate() {
                    let got = response_db(&cascade, f64::from(BAND_FREQUENCIES[band]), rate);
                    assert!(
                        (got - f64::from(*wanted)).abs() < 0.8,
                        "{name} at {} Hz, {rate}: {got:.2} dB instead of {wanted}",
                        BAND_FREQUENCIES[band]
                    );
                }
            }
        }
    }

    #[test]
    fn neighbouring_bands_do_not_pile_up() {
        // The plain cascade of the same bells would reach about +11 dB here.
        let mut sliders = [0.0; BANDS];
        sliders[2..6].fill(6.0);
        let cascade = filters(&solve(&sliders, 48_000.0), 48_000.0);
        let mut frequency = 20.0;
        while frequency < 20_000.0 {
            let got = response_db(&cascade, frequency, 48_000.0);
            assert!(got < 7.0, "{got:.2} dB at {frequency:.0} Hz");
            frequency *= 1.05;
        }
        for frequency in [177.0, 354.0, 707.0] {
            let got = response_db(&cascade, frequency, 48_000.0);
            assert!((got - 6.0).abs() < 1.0, "between centres: {got:.2} dB at {frequency} Hz");
        }
    }

    #[test]
    fn a_flat_curve_is_no_filter_and_no_preamp() {
        let gains = solve(&[0.0; BANDS], 44_100.0);
        let cascade = filters(&gains, 44_100.0);
        assert!(cascade.iter().all(|c| *c == Coefficients::IDENTITY));
        assert_eq!(preamp_db(&cascade, 44_100.0), 0.0);
    }

    #[test]
    fn the_preamp_keeps_the_loudness_and_never_amplifies() {
        for (name, sliders) in PRESETS {
            let preamp = preamp_db(&filters(&solve(&sliders, 48_000.0), 48_000.0), 48_000.0);
            assert!((-6.0..=0.0).contains(&preamp), "{name}: {preamp:.2} dB");
        }
    }

    #[test]
    fn bands_above_nyquist_are_neutral() {
        assert_eq!(Coefficients::peaking(16_000.0, 6.0, 22_050.0), Coefficients::IDENTITY);
        let gains = solve(&[6.0; BANDS], 22_050.0);
        assert_eq!(gains[9], 0.0);
        assert!(gains.iter().all(|g| g.is_finite()));
    }
}
