//! Single estimate chosen by the heuristic of the Microsoft resource
//! estimator.
//!
//! The heuristic only chooses the code parameter, the factory and the number
//! of factory copies. The estimate itself comes from
//! [`Architecture::evaluate`], like every other estimate.

use std::{borrow::Cow, cmp::Ordering, rc::Rc};

use resource_estimator::estimates as ms;

use crate::{
    architecture::Architecture,
    blocks::LogicalCost,
    code::Code,
    estimate::{ErrorBudget, Estimate, EstimationError},
    factories::{Factory, FactoryModel},
    instructions::InstructionSet,
    layout::Layout,
    noise::NoiseModel,
    num::{ceil_to_u64, to_f64},
};

/// Estimate of `cost` chosen by the heuristic, for an algorithm with one type
/// of magic state.
pub(crate) fn estimate<N, C, I, F, L>(
    architecture: &Architecture<N, C, I, F, L>,
    cost: &LogicalCost,
    budget: &ErrorBudget,
) -> Result<Estimate<C::Parameter>, EstimationError>
where
    N: NoiseModel,
    C: Code,
    I: InstructionSet,
    F: FactoryModel<N, C>,
    L: Layout<C>,
{
    let mut types = cost.magic_states.iter();
    let (Some((state, num_states)), None) = (types.next(), types.next()) else {
        return Err(EstimationError::SeveralMagicStateTypes);
    };

    // The heuristic requires the same error rates as these two checks.
    let logical_qubits = architecture.layout.logical_qubits(cost.qubits);
    let depth = ceil_to_u64(cost.depth);
    let required_logical_error_rate = budget.logical / to_f64(logical_qubits * depth);
    let code = &architecture.code;
    if code.parameters().all(|p| {
        code.logical_error_rate(&architecture.noise, &p).total() / to_f64(code.logical_qubits(&p))
            > required_logical_error_rate
    }) {
        return Err(EstimationError::LogicalBudgetTooSmall);
    }

    let required_magic_state_error_rate = budget.magic_states / to_f64(num_states);
    let factories = architecture.factories(state)?;
    if factories
        .iter()
        .all(|f| f.error_probability > required_magic_state_error_rate)
    {
        return Err(EstimationError::MagicStateBudgetTooSmall);
    }
    let factories = factories.into_iter().map(MsFactory).collect();
    let estimation = ms::PhysicalResourceEstimation::new(
        MsCode {
            noise: &architecture.noise,
            code: &architecture.code,
        },
        Rc::new(()),
        MsFactories(factories),
        Rc::new(MsOverhead {
            logical_qubits,
            depth,
            num_states,
        }),
    );
    let result = estimation
        .estimate(&ms::ErrorBudget::new(
            budget.logical,
            budget.magic_states,
            budget.rotations,
        ))
        .map_err(|e| EstimationError::Heuristic(e.to_string()))?;

    let part = result.factory_parts()[0]
        .as_ref()
        .ok_or_else(|| EstimationError::Heuristic("no factory chosen".into()))?;
    architecture.evaluate(
        cost,
        result.logical_patch().code_parameter().clone(),
        vec![(part.factory().0.clone(), part.copies())],
    )
}

/// A code with its noise model, as a Microsoft error correction code.
struct MsCode<'a, N, C> {
    noise: &'a N,
    code: &'a C,
}

impl<N: NoiseModel, C: Code> ms::ErrorCorrection for MsCode<'_, N, C> {
    type Qubit = ();
    type Parameter = C::Parameter;

    fn physical_qubits(&self, parameter: &C::Parameter) -> Result<u64, String> {
        Ok(self.code.physical_qubits(parameter))
    }

    fn logical_qubits(&self, parameter: &C::Parameter) -> Result<u64, String> {
        Ok(self.code.logical_qubits(parameter))
    }

    fn logical_cycle_time(&self, (): &(), parameter: &C::Parameter) -> Result<u64, String> {
        Ok(self.code.logical_cycle_time_ns(self.noise, parameter))
    }

    fn logical_error_rate(&self, (): &(), parameter: &C::Parameter) -> Result<f64, String> {
        Ok(self.code.logical_error_rate(self.noise, parameter).total())
    }

    fn compute_code_parameter(
        &self,
        qubit: &(),
        required_logical_error_rate: f64,
    ) -> Result<C::Parameter, String> {
        self.compute_code_parameter_for_smallest_size(qubit, required_logical_error_rate)
    }

    fn code_parameter_range(
        &self,
        lower_bound: Option<&C::Parameter>,
    ) -> impl Iterator<Item = C::Parameter> {
        self.code
            .parameters()
            .skip_while(move |parameter| lower_bound.is_some_and(|bound| parameter != bound))
    }

    /// Fewer physical qubits first, then a shorter logical cycle.
    fn code_parameter_cmp(&self, (): &(), p1: &C::Parameter, p2: &C::Parameter) -> Ordering {
        let key = |p| {
            (
                self.code.physical_qubits(p),
                self.code.logical_cycle_time_ns(self.noise, p),
            )
        };
        key(p1).cmp(&key(p2))
    }
}

/// A factory, as a Microsoft factory.
#[derive(Clone)]
struct MsFactory<P>(Factory<P>);

impl<P: Clone> ms::Factory for MsFactory<P> {
    type Parameter = P;

    fn physical_qubits(&self) -> u64 {
        self.0.physical_qubits
    }

    fn duration(&self) -> u64 {
        self.0.duration_ns
    }

    fn num_output_states(&self) -> u64 {
        self.0.output_states
    }

    fn max_code_parameter(&self) -> Option<Cow<'_, P>> {
        Some(Cow::Borrowed(&self.0.code_parameter))
    }
}

/// The factories of one magic state type, as a Microsoft factory builder.
struct MsFactories<P>(Vec<MsFactory<P>>);

impl<N: NoiseModel, C: Code> ms::FactoryBuilder<MsCode<'_, N, C>> for MsFactories<C::Parameter> {
    type Factory = MsFactory<C::Parameter>;

    /// Factories that reach `output_error_rate`, sorted by space-time volume.
    fn find_factories(
        &self,
        _code: &MsCode<'_, N, C>,
        _qubit: &Rc<()>,
        _magic_state_type: usize,
        output_error_rate: f64,
        _max_code_parameter: &C::Parameter,
    ) -> Result<Vec<Cow<'_, Self::Factory>>, String> {
        let mut factories: Vec<_> = self
            .0
            .iter()
            .filter(|f| f.0.error_probability <= output_error_rate)
            .map(Cow::Borrowed)
            .collect();
        if factories.is_empty() {
            return Err(format!(
                "no factory reaches the error probability {output_error_rate:.3e}"
            ));
        }
        factories.sort_by_key(|f| f.0.physical_qubits * f.0.duration_ns);
        Ok(factories)
    }
}

/// Logical resources of the algorithm, as a Microsoft layout overhead.
struct MsOverhead {
    logical_qubits: u64,
    depth: u64,
    num_states: u64,
}

impl ms::Overhead for MsOverhead {
    fn logical_qubits(&self) -> Result<u64, String> {
        Ok(self.logical_qubits)
    }

    fn logical_depth(&self, _budget: &ms::ErrorBudget) -> Result<u64, String> {
        Ok(self.depth)
    }

    fn num_magic_states(&self, _budget: &ms::ErrorBudget, _index: usize) -> Result<u64, String> {
        Ok(self.num_states)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        blocks::MagicStateType, code::RepetitionCode, factories::ToffoliTable, noise::K1K2Noise,
    };
    use ms::FactoryBuilder;

    fn builder() -> MsFactories<crate::code::CodeParameter> {
        let factories = ToffoliTable::default()
            .factories(
                &K1K2Noise::default(),
                &RepetitionCode::new(),
                MagicStateType::Toffoli,
            )
            .expect("valid noise");
        MsFactories(factories.into_iter().map(MsFactory).collect())
    }

    fn find(rate: f64) -> Result<Vec<Factory<crate::code::CodeParameter>>, String> {
        let noise = K1K2Noise::default();
        let code = RepetitionCode::new();
        let ms_code = MsCode {
            noise: &noise,
            code: &code,
        };
        let builder = builder();
        let factories = builder.find_factories(
            &ms_code,
            &Rc::new(()),
            0,
            rate,
            &crate::code::CodeParameter::new(49, 30.0),
        )?;
        Ok(factories.into_iter().map(|f| f.0.clone()).collect())
    }

    #[test]
    fn find_factories_filters_by_error_and_sorts_by_volume() {
        let factories = find(1e-6).expect("should find factories");
        assert!(!factories.is_empty());
        for factory in &factories {
            assert!(factory.error_probability <= 1e-6);
        }
        for pair in factories.windows(2) {
            assert!(
                pair[0].physical_qubits * pair[0].duration_ns
                    <= pair[1].physical_qubits * pair[1].duration_ns
            );
        }
    }

    #[test]
    fn find_factories_fails_below_lowest_error_probability() {
        assert!(find(3e-14).is_err());
    }
}
