//! Placement of the algorithm qubits and of the factories on the chip.

use crate::{
    code::{Code, RepetitionCode},
    estimate::FactoryPart,
};

/// Placement of logical qubits and factories, routing included.
pub trait Layout<C: Code> {
    /// Number of logical qubits for `qubits` algorithm qubits, routing
    /// included. Each of them can fail at each logical cycle.
    fn logical_qubits(&self, qubits: u64) -> u64;

    /// Total number of physical qubits for `qubits` algorithm qubits.
    fn physical_qubits(
        &self,
        code: &C,
        parameter: &C::Parameter,
        qubits: u64,
        factory_parts: &[FactoryPart<C::Parameter>],
    ) -> u64;
}

/// Layout of [arXiv:2302.06639](https://arxiv.org/abs/2302.06639) (p. 27):
/// - a row of algorithm qubits, with one "horizontal" routing qubit for every
///   two algorithm qubits, plus one between the algorithm and the factories,
/// - a row of factories,
/// - "vertical" routing qubits for all-to-all connectivity.
#[derive(Clone, Copy, Debug, Default)]
pub struct RepetitionLayout;

impl Layout<RepetitionCode> for RepetitionLayout {
    fn logical_qubits(&self, qubits: u64) -> u64 {
        let horizontal_routing = qubits.div_ceil(2) + 1;
        qubits + horizontal_routing
    }

    /// The boundary between the factories and the algorithm qubits must be
    /// wide enough for both sides to stay all-to-all connected, so it is sized
    /// to the larger of the two code distances. It adds 2 qubits per unit of
    /// distance between them.
    fn physical_qubits(
        &self,
        code: &RepetitionCode,
        parameter: &<RepetitionCode as Code>::Parameter,
        qubits: u64,
        factory_parts: &[FactoryPart<<RepetitionCode as Code>::Parameter>],
    ) -> u64 {
        let algorithm_patches = self
            .logical_qubits(qubits)
            .div_ceil(code.logical_qubits(parameter));
        let algorithm = algorithm_patches * code.physical_qubits(parameter);

        let factories: u64 = factory_parts.iter().map(FactoryPart::physical_qubits).sum();
        let factory_patches: u64 = factory_parts
            .iter()
            .map(|part| part.copies * part.factory.patches)
            .sum();

        let vertical_routing = 2 * (3 * (algorithm_patches + factory_patches) - 1);
        let boundary = factory_parts
            .iter()
            .map(|part| {
                2 * part
                    .factory
                    .code_parameter
                    .distance
                    .abs_diff(parameter.distance)
            })
            .max()
            .unwrap_or_default();

        algorithm + factories + vertical_routing + boundary
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        blocks::MagicStateType, code::CodeParameter, factories::FactoryModel,
        factories::ToffoliTable, noise::K1K2Noise,
    };

    #[test]
    /// One horizontal routing qubit for every two algorithm qubits, plus one
    /// between the algorithm and the factories.
    fn logical_qubits_add_horizontal_routing() {
        for (qubits, expected) in [(0, 1), (1, 3), (2, 4), (3, 6), (40, 61), (2333, 3501)] {
            assert_eq!(RepetitionLayout.logical_qubits(qubits), expected);
        }
    }

    #[test]
    fn physical_qubits_without_factories() {
        let code = RepetitionCode::new();
        let parameter = CodeParameter::new(9, 10.0);
        // 61 patches of 17 qubits, and 2 * (3 * 61 - 1) vertical routing qubits.
        assert_eq!(
            RepetitionLayout.physical_qubits(&code, &parameter, 40, &[]),
            61 * 17 + 2 * (3 * 61 - 1)
        );
    }

    #[test]
    fn physical_qubits_with_factories() {
        let code = RepetitionCode::new();
        let parameter = CodeParameter::new(9, 10.0);
        let factory = ToffoliTable::default()
            .factories(&K1K2Noise::default(), &code, MagicStateType::Toffoli)
            .expect("valid noise")
            .swap_remove(3); // d=5
        let part = FactoryPart {
            factory,
            copies: 4,
            runs: 1,
        };
        // Algorithm patches, factories (5 patches of 9 qubits each), vertical
        // routing over 61 + 4 * 5 patches, and 2 qubits per unit of distance
        // between d=9 and d=5.
        assert_eq!(
            RepetitionLayout.physical_qubits(&code, &parameter, 40, &[part]),
            61 * 17 + 4 * 5 * 9 + 2 * (3 * (61 + 4 * 5) - 1) + 2 * 4
        );
    }
}
