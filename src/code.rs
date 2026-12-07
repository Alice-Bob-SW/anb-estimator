//! Quantum error correction codes.
//!
//! A code turns physical cat qubits into logical patches. For each code
//! parameter, it gives the size of a patch, the duration of a logical cycle,
//! and the logical error rates per cycle.

use std::fmt::{Debug, Display};

use crate::{noise::NoiseModel, num::round_to_u64, num::to_f64};

/// Logical error probabilities, split into phase flips and bit flips.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LogicalErrorRate {
    /// Probability of a logical phase flip.
    pub phase_flip: f64,
    /// Probability of a logical bit flip.
    pub bit_flip: f64,
}

impl LogicalErrorRate {
    /// Probability of a logical phase flip or bit flip, to first order.
    #[must_use]
    pub fn total(&self) -> f64 {
        self.phase_flip + self.bit_flip
    }

    /// Both probabilities multiplied by `factor`.
    #[must_use]
    pub fn scaled(&self, factor: f64) -> Self {
        Self {
            phase_flip: self.phase_flip * factor,
            bit_flip: self.bit_flip * factor,
        }
    }
}

/// A quantum error correction code.
pub trait Code {
    /// Parameters of one patch of the code, for example its distance.
    type Parameter: Clone + Debug + PartialEq;

    /// All code parameters the estimator searches, cheapest first.
    fn parameters(&self) -> impl Iterator<Item = Self::Parameter>;

    /// Number of physical qubits in one patch.
    fn physical_qubits(&self, parameter: &Self::Parameter) -> u64;

    /// Number of logical qubits in one patch.
    fn logical_qubits(&self, parameter: &Self::Parameter) -> u64;

    /// Duration of one logical cycle, in ns.
    fn logical_cycle_time_ns(&self, noise: &impl NoiseModel, parameter: &Self::Parameter) -> u64;

    /// Logical error probabilities of one patch during one logical cycle.
    fn logical_error_rate(
        &self,
        noise: &impl NoiseModel,
        parameter: &Self::Parameter,
    ) -> LogicalErrorRate;
}

/// Repetition code of cat qubits, which corrects phase flips
/// ([arXiv:2302.06639](https://arxiv.org/abs/2302.06639)).
///
/// One logical cycle has `d` rounds of stabilizer measurements, and each round
/// lasts 5 time steps.
#[derive(Clone, Debug)]
pub struct RepetitionCode {
    threshold: f64,
    prefactor: f64,
    max_distance: u64,
    max_alpha_sq: u64,
}

impl RepetitionCode {
    /// Repetition code of [arXiv:2302.06639](https://arxiv.org/abs/2302.06639).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Logical phase-flip probability per round
    /// ([arXiv:2302.06639](https://arxiv.org/abs/2302.06639), p. 3, eq. 4).
    fn phase_flip_per_round(&self, noise: &impl NoiseModel, parameter: &CodeParameter) -> f64 {
        let exponent =
            i32::try_from(parameter.distance.div_ceil(2)).expect("code distance is too large");
        self.prefactor
            * (noise.phase_flip_strength(parameter.alpha_sq) / self.threshold).powi(exponent)
    }

    /// Logical bit-flip probability per round: one bit flip in any of the
    /// 2(d-1) CX gates of a round
    /// ([arXiv:2302.06639](https://arxiv.org/abs/2302.06639), eq. 3).
    fn bit_flip_per_round(noise: &impl NoiseModel, parameter: &CodeParameter) -> f64 {
        let num_cx = 2 * (parameter.distance - 1);
        to_f64(num_cx) * noise.cx_bit_flip_probability(parameter.alpha_sq)
    }
}

impl Default for RepetitionCode {
    /// Values from [arXiv:2302.06639](https://arxiv.org/abs/2302.06639):
    /// - threshold 0.013 and prefactor 0.056, fitted on circuit-level
    ///   simulations (p. 4, eq. 3, p. 29, Fig. 26),
    /// - odd distances up to 49 and integer |α|² up to 30 for the search.
    fn default() -> Self {
        Self {
            threshold: 0.013,
            prefactor: 5.6e-2,
            max_distance: 49,
            max_alpha_sq: 30,
        }
    }
}

/// Parameters of a repetition code patch.
#[derive(Clone, Debug, PartialEq)]
pub struct CodeParameter {
    /// Code distance.
    pub distance: u64,
    /// Average number of photons |α|² in each cat qubit.
    pub alpha_sq: f64,
}

impl CodeParameter {
    /// Parameter with code distance `distance` and |α|² = `alpha_sq`.
    #[must_use]
    pub fn new(distance: u64, alpha_sq: f64) -> Self {
        Self { distance, alpha_sq }
    }
}

impl Display for CodeParameter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (|ɑ|² = {})", self.distance, self.alpha_sq)
    }
}

impl Code for RepetitionCode {
    type Parameter = CodeParameter;

    /// Odd distances in increasing order, then integer |α|² in increasing
    /// order.
    fn parameters(&self) -> impl Iterator<Item = CodeParameter> {
        let max_alpha_sq = self.max_alpha_sq;
        (1..=self.max_distance)
            .step_by(2)
            .flat_map(move |distance| {
                (1..=max_alpha_sq)
                    .map(move |alpha_sq| CodeParameter::new(distance, to_f64(alpha_sq)))
            })
    }

    /// d data qubits and d-1 ancilla qubits
    /// ([arXiv:2302.06639](https://arxiv.org/abs/2302.06639), p. 27).
    fn physical_qubits(&self, parameter: &CodeParameter) -> u64 {
        2 * parameter.distance - 1
    }

    fn logical_qubits(&self, _parameter: &CodeParameter) -> u64 {
        1
    }

    /// d rounds of 5 time steps
    /// ([arXiv:2302.06639](https://arxiv.org/abs/2302.06639), p. 28).
    fn logical_cycle_time_ns(&self, noise: &impl NoiseModel, parameter: &CodeParameter) -> u64 {
        round_to_u64(5.0 * noise.time_step_ns() * to_f64(parameter.distance))
    }

    /// d rounds of the per-round error probabilities
    /// ([arXiv:2302.06639](https://arxiv.org/abs/2302.06639), p. 4, eq. 3
    /// and app. E2, p. 27).
    fn logical_error_rate(
        &self,
        noise: &impl NoiseModel,
        parameter: &CodeParameter,
    ) -> LogicalErrorRate {
        LogicalErrorRate {
            phase_flip: self.phase_flip_per_round(noise, parameter),
            bit_flip: Self::bit_flip_per_round(noise, parameter),
        }
        .scaled(to_f64(parameter.distance))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::noise::K1K2Noise;

    fn assert_close(actual: f64, expected: f64, relative_tolerance: f64) {
        assert!(
            (actual - expected).abs() <= relative_tolerance * expected.abs(),
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    /// Expected values from arXiv:2302.06639 (eq. 3, eq. 4, eq. D8):
    /// `d*(5.6e-2*(alpha_sq^0.86 * k1_k2/0.013)^((d+1)/2) + 2*(d-1)*0.5*exp(-2*alpha_sq))`.
    fn logical_error_rate_matches_paper_formula() {
        let code = RepetitionCode::new();
        let noise = K1K2Noise::default();

        let cases = [
            (3, 3.75, 3.3195e-3),
            (5, 7.15, 1.2341e-5),
            (7, 9.71, 1.5496e-7),
            (9, 11.64, 5.5894e-9),
            (11, 15.0, 1.0443e-11),
            (13, 20.0, 8.5464e-15),
        ];

        for (distance, alpha_sq, expected) in cases {
            let parameter = CodeParameter::new(distance, alpha_sq);
            let actual = code.logical_error_rate(&noise, &parameter).total();
            assert_close(actual, expected, 1e-4);
        }
    }

    #[test]
    fn physical_qubits_is_two_d_minus_one() {
        let code = RepetitionCode::new();
        for distance in [1, 3, 5, 9, 49] {
            let parameter = CodeParameter::new(distance, 10.0);
            assert_eq!(code.physical_qubits(&parameter), 2 * distance - 1);
        }
    }

    #[test]
    fn logical_cycle_time_is_500_times_d() {
        let code = RepetitionCode::new();
        let noise = K1K2Noise::default();
        for distance in [1, 3, 5, 9, 49] {
            let parameter = CodeParameter::new(distance, 10.0);
            assert_eq!(
                code.logical_cycle_time_ns(&noise, &parameter),
                500 * distance
            );
        }
    }

    #[test]
    /// Checks the bit-flip-dominated regime only. Past `alpha_sq` ~17 (at
    /// d=9) the phase-flip term takes over and the rate rises again; that
    /// is expected, not a defect.
    fn logical_error_rate_decreases_with_alpha_sq() {
        let code = RepetitionCode::new();
        let noise = K1K2Noise::default();
        let distance = 9;

        let mut previous = f64::INFINITY;
        for alpha_sq in 3..=16 {
            let parameter = CodeParameter::new(distance, f64::from(alpha_sq));
            let current = code.logical_error_rate(&noise, &parameter).total();
            assert!(
                current < previous,
                "logical_error_rate should decrease as alpha_sq grows (alpha_sq={alpha_sq})"
            );
            previous = current;
        }
    }

    #[test]
    fn parameters_are_odd_distances_then_integer_alpha_sq() {
        let parameters: Vec<_> = RepetitionCode::new().parameters().collect();
        assert_eq!(parameters.len(), 25 * 30);
        assert_eq!(parameters[0], CodeParameter::new(1, 1.0));
        assert_eq!(parameters[1], CodeParameter::new(1, 2.0));
        assert_eq!(parameters[30], CodeParameter::new(3, 1.0));
        assert_eq!(
            parameters[parameters.len() - 1],
            CodeParameter::new(49, 30.0)
        );
    }
}
