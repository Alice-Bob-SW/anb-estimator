//! Physical noise models of cat qubits.
//!
//! A noise model gives the physical quantities that the error correction code
//! and the magic state factories need:
//! - the duration of a time step 1/κ₂,
//! - the phase-flip strength of a cat qubit,
//! - the bit-flip probability of a CX gate.
//!
//! The average number of photons |α|² is a code parameter, so the noise model
//! takes it as an argument.

/// Physical noise of a cat qubit.
pub trait NoiseModel {
    /// Duration of one time step 1/κ₂, in ns. Gate times are multiples of it.
    fn time_step_ns(&self) -> f64;

    /// Phase-flip strength of a cat qubit with |α|² = `alpha_sq`. The
    /// repetition code compares it to its threshold
    /// ([arXiv:2302.06639](https://arxiv.org/abs/2302.06639), eq. 4).
    fn phase_flip_strength(&self, alpha_sq: f64) -> f64;

    /// Bit-flip probability of a CX gate between cat qubits with |α|² =
    /// `alpha_sq`.
    fn cx_bit_flip_probability(&self, alpha_sq: f64) -> f64;
}

/// Noise set by the ratio κ₁/κ₂ of the one- and two-photon loss rates, and by
/// the time step 1/κ₂.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct K1K2Noise {
    k1_k2: f64,
    time_step_ns: f64,
}

impl K1K2Noise {
    /// Noise with ratio κ₁/κ₂ = `k1_k2` and time step 1/κ₂ = `time_step_ns`.
    ///
    /// # Panics
    /// If `k1_k2` is negative or `time_step_ns` is not positive, or if either
    /// is not finite.
    pub fn new(k1_k2: f64, time_step_ns: f64) -> Self {
        assert!(
            k1_k2.is_finite() && k1_k2 >= 0.0,
            "κ₁/κ₂ must be finite and non-negative, not {k1_k2}"
        );
        assert!(
            time_step_ns.is_finite() && time_step_ns > 0.0,
            "1/κ₂ must be finite and positive, not {time_step_ns} ns"
        );
        Self {
            k1_k2,
            time_step_ns,
        }
    }

    /// Ratio κ₁/κ₂.
    #[must_use]
    pub fn k1_k2(&self) -> f64 {
        self.k1_k2
    }
}

impl Default for K1K2Noise {
    /// κ₁/κ₂ = 1e-5 and 1/κ₂ = 100 ns, as in
    /// [arXiv:2302.06639](https://arxiv.org/abs/2302.06639) (p. 2).
    fn default() -> Self {
        Self::new(1e-5, 100.0)
    }
}

impl NoiseModel for K1K2Noise {
    fn time_step_ns(&self) -> f64 {
        self.time_step_ns
    }

    /// |α|^1.72 κ₁/κ₂, from the fit of the repetition code performance
    /// ([arXiv:2302.06639](https://arxiv.org/abs/2302.06639), eq. 4).
    fn phase_flip_strength(&self, alpha_sq: f64) -> f64 {
        alpha_sq.powf(0.86) * self.k1_k2
    }

    /// 0.5 exp(-2|α|²), estimated with full process tomography
    /// ([arXiv:2302.06639](https://arxiv.org/abs/2302.06639), p. 26, eq. D8).
    fn cx_bit_flip_probability(&self, alpha_sq: f64) -> f64 {
        0.5 * (-2.0 * alpha_sq).exp()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "1/κ₂ must be finite and positive")]
    fn zero_time_step_is_refused() {
        let _ = K1K2Noise::new(1e-5, 0.0);
    }

    #[test]
    #[should_panic(expected = "κ₁/κ₂ must be finite and non-negative")]
    fn negative_k1_k2_is_refused() {
        let _ = K1K2Noise::new(-1e-5, 100.0);
    }
}
