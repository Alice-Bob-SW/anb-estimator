//! Cost of logical gates on a given code.

use crate::{
    blocks::{MagicStateType, MagicStates},
    gates::Gate,
};

/// Cost of one logical gate.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GateCost {
    /// Duration, in logical cycles.
    pub cycles: f64,
    /// Magic states consumed.
    pub magic_states: MagicStates,
}

/// Cost of each logical gate on a code.
pub trait InstructionSet {
    /// Cost of one `gate`.
    fn cost(&self, gate: Gate) -> GateCost;
}

/// Gate costs on the repetition code of
/// [arXiv:2302.06639](https://arxiv.org/abs/2302.06639):
/// - CX, CY and CZ cost one CX: 2.2 cycles,
/// - SWAP costs 3 CX,
/// - CCX costs 10.1 cycles and one Toffoli magic state,
/// - these cost nothing:
///   - one-qubit gates,
///   - measurements,
///   - resets.
#[derive(Clone, Copy, Debug, Default)]
pub struct RepetitionInstructionSet;

impl RepetitionInstructionSet {
    /// One CX: 2 cycles, plus 0.2 cycles for the measurement (1 of the 5 steps
    /// of a round, as in the open source code)
    /// ([arXiv:2302.06639](https://arxiv.org/abs/2302.06639), p. 30, Fig. 27).
    const CX_CYCLES: f64 = 2.2;

    /// One CCX: 3 CX, then 1.5 CX on average depending on a measurement
    /// outcome, then one measurement
    /// ([arXiv:2302.06639](https://arxiv.org/abs/2302.06639), p. 36, Fig. 33).
    const CCX_CYCLES: f64 = 10.1;
}

impl InstructionSet for RepetitionInstructionSet {
    fn cost(&self, gate: Gate) -> GateCost {
        match gate {
            Gate::Cx | Gate::Cy | Gate::Cz => GateCost {
                cycles: Self::CX_CYCLES,
                magic_states: MagicStates::none(),
            },
            Gate::Swap => GateCost {
                cycles: 3.0 * Self::CX_CYCLES,
                magic_states: MagicStates::none(),
            },
            Gate::Ccx => GateCost {
                cycles: Self::CCX_CYCLES,
                magic_states: MagicStates::of(MagicStateType::Toffoli, 1),
            },
            Gate::H
            | Gate::S
            | Gate::SAdj
            | Gate::X
            | Gate::Y
            | Gate::Z
            | Gate::Measure
            | Gate::Reset => GateCost::default(),
        }
    }
}
