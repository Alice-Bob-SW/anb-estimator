//! Magic state factories.
//!
//! A [`FactoryModel`] lists the factories that can produce a type of magic
//! state on a given code and noise. The estimator chooses one of them and the
//! number of copies.

use crate::{
    blocks::MagicStateType,
    code::{Code, CodeParameter, RepetitionCode},
    noise::{K1K2Noise, NoiseModel},
    num::{round_to_u64, to_f64},
};

/// A magic state factory, with its performance on a given code and noise.
#[derive(Clone, Debug, PartialEq)]
pub struct Factory<P> {
    /// Type of the magic states it produces.
    pub state: MagicStateType,
    /// Code parameter inside the factory. It can differ from the one of the
    /// algorithm qubits.
    pub code_parameter: P,
    /// Logical error probability of each output state.
    pub error_probability: f64,
    /// Number of code patches, routing included.
    pub patches: u64,
    /// Number of physical qubits.
    pub physical_qubits: u64,
    /// Average duration of one run, retries included, in ns.
    pub duration_ns: u64,
    /// Number of magic states produced by one run.
    pub output_states: u64,
}

/// Factories available for a code and a noise model.
pub trait FactoryModel<N: NoiseModel, C: Code> {
    /// Factories that produce magic states of type `state`.
    ///
    /// # Errors
    /// If this model has no factory for `state`, or is not valid for `noise`.
    fn factories(
        &self,
        noise: &N,
        code: &C,
        state: MagicStateType,
    ) -> Result<Vec<Factory<C::Parameter>>, String>;
}

/// Toffoli magic state factories based on fault-tolerant measurement of the
/// stabilizers of the Toffoli magic state
/// ([arXiv:2302.06639](https://arxiv.org/abs/2302.06639)).
///
/// Their error and acceptance probabilities were computed for κ₁/κ₂ = 1e-5
/// (Table III, p. 35), so this model is valid only for that noise.
#[derive(Clone, Debug)]
pub struct ToffoliTable {
    rows: Vec<ToffoliRow>,
}

/// One row of Table III of [arXiv:2302.06639](https://arxiv.org/abs/2302.06639).
#[derive(Clone, Debug)]
struct ToffoliRow {
    code_parameter: CodeParameter,
    error_probability: f64,
    steps: u64,
    acceptance_probability: f64,
}

impl ToffoliTable {
    /// κ₁/κ₂ used to compute Table III.
    const K1_K2: f64 = 1e-5;

    /// Number of time steps 1/κ₂ of one adiabatic CX at |α|² = 1, from the
    /// open source code (89 in arXiv:2302.06639, p. 32). The CX gate time is
    /// this value divided by |α|².
    const CX_TIME_STEPS: f64 = 89.2;

    /// Each factory has 4 logical qubits and 1 routing qubit
    /// ([arXiv:2302.06639](https://arxiv.org/abs/2302.06639), p. 27).
    const PATCHES: u64 = 5;
}

impl Default for ToffoliTable {
    /// Table III of [arXiv:2302.06639](https://arxiv.org/abs/2302.06639), p. 35.
    fn default() -> Self {
        let rows = [
            (3, 3.75, 1.05e-3, 23, 0.84),
            (3, 5.08, 1.02e-4, 29, 0.745), // alpha_sq is 3.93 in v2 of the paper, should be 5.08 (typo)
            (3, 5.32, 8.14e-5, 35, 0.66),
            (5, 7.15, 4.62e-6, 46, 0.456),
            (5, 8.18, 7.00e-7, 53, 0.362),
            (5, 8.38, 5.36e-7, 60, 0.288),
            (7, 9.71, 6.14e-8, 73, 0.148),
            (7, 10.76, 8.40e-9, 81, 0.105),
            (7, 11.06, 5.16e-9, 89, 0.0727),
            (9, 11.64, 2.28e-9, 104, 0.0262),
            (9, 12.83, 2.30e-10, 113, 0.0154),
            (9, 13.44, 7.36e-11, 122, 0.00975),
            (19, 17.35, 7.90e-12, 9576, 1.0),
            (21, 18.94, 5.40e-13, 14112, 1.0),
            (23, 20.53, 3.74e-14, 21344, 1.0),
        ];
        Self {
            rows: rows
                .into_iter()
                .map(
                    |(distance, alpha_sq, error_probability, steps, acceptance_probability)| {
                        ToffoliRow {
                            code_parameter: CodeParameter::new(distance, alpha_sq),
                            error_probability,
                            steps,
                            acceptance_probability,
                        }
                    },
                )
                .collect(),
        }
    }
}

impl FactoryModel<K1K2Noise, RepetitionCode> for ToffoliTable {
    /// The factories of Table III, in the order of the table.
    ///
    /// The duration of a run is `steps` adiabatic CX gates, divided by the
    /// acceptance probability to account for retries
    /// ([arXiv:2302.06639](https://arxiv.org/abs/2302.06639), p. 32).
    fn factories(
        &self,
        noise: &K1K2Noise,
        code: &RepetitionCode,
        state: MagicStateType,
    ) -> Result<Vec<Factory<CodeParameter>>, String> {
        match state {
            MagicStateType::Toffoli => {}
        }
        if (noise.k1_k2() - Self::K1_K2).abs() > 1e-12 {
            return Err(format!(
                "the Toffoli factories of arXiv:2302.06639 are only valid for κ₁/κ₂ = {}, not {}",
                Self::K1_K2,
                noise.k1_k2()
            ));
        }

        Ok(self
            .rows
            .iter()
            .map(|row| {
                let cx_time =
                    Self::CX_TIME_STEPS * noise.time_step_ns() / row.code_parameter.alpha_sq;
                Factory {
                    state,
                    code_parameter: row.code_parameter.clone(),
                    error_probability: row.error_probability,
                    patches: Self::PATCHES,
                    physical_qubits: Self::PATCHES * code.physical_qubits(&row.code_parameter),
                    duration_ns: round_to_u64(
                        cx_time * to_f64(row.steps) / row.acceptance_probability,
                    ),
                    output_states: 1,
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn factories() -> Vec<Factory<CodeParameter>> {
        ToffoliTable::default()
            .factories(
                &K1K2Noise::default(),
                &RepetitionCode::new(),
                MagicStateType::Toffoli,
            )
            .expect("valid noise")
    }

    #[test]
    /// A factory has 5 lines: 4 logical qubits and 1 routing qubit. Each
    /// line has 2d-1 physical qubits: d data qubits and d-1 ancilla qubits
    /// (arXiv:2302.06639, Fig. 25).
    fn physical_qubits_is_five_times_two_d_minus_one() {
        for factory in factories() {
            let d = factory.code_parameter.distance;
            assert_eq!(factory.physical_qubits, 5 * (2 * d - 1));
        }
    }

    #[test]
    /// Duration = 89.2 * 100 ns / alpha^2 * steps / acceptance, rounded.
    fn durations_match_formula() {
        let factories = factories();
        // (3, 3.75, steps 23, acceptance 0.84)
        assert_eq!(factories[0].duration_ns, 65_130);
        // (23, 20.53, steps 21344, acceptance 1.0)
        assert_eq!(factories[14].duration_ns, 9_273_672);
    }

    #[test]
    fn table_has_fifteen_factories_with_decreasing_error() {
        let factories = factories();
        assert_eq!(factories.len(), 15);
        for pair in factories.windows(2) {
            assert!(pair[1].error_probability < pair[0].error_probability);
        }
    }

    #[test]
    fn other_noise_is_refused() {
        let result = ToffoliTable::default().factories(
            &K1K2Noise::new(1e-4, 100.0),
            &RepetitionCode::new(),
            MagicStateType::Toffoli,
        );
        assert!(result.is_err());
    }
}
