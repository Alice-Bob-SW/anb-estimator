//! The set of models that describes a machine, and the estimation entry points.

use crate::{
    blocks::{Block, LogicalCost, MagicStateType},
    code::{Code, RepetitionCode},
    estimate::{ErrorBudget, Estimate, EstimationError, FactoryPart, fastest_index},
    factories::{Factory, FactoryModel, ToffoliTable},
    heuristic,
    instructions::{InstructionSet, RepetitionInstructionSet},
    layout::{Layout, RepetitionLayout},
    noise::{K1K2Noise, NoiseModel},
    num::{ceil_to_u64, to_f64},
    search,
};

/// One model for each part of the machine.
#[derive(Clone, Debug, Default)]
pub struct Architecture<N, C, I, F, L> {
    /// Noise of the physical cat qubits.
    pub noise: N,
    /// Error correction code.
    pub code: C,
    /// Cost of the logical gates on the code.
    pub instructions: I,
    /// Magic state factories.
    pub factories: F,
    /// Placement of qubits and factories.
    pub layout: L,
}

/// Architecture of [arXiv:2302.06639](https://arxiv.org/abs/2302.06639): cat
/// qubits with κ₁/κ₂ = 1e-5, repetition code, and the Toffoli factories of
/// Table III.
pub type RepetitionArchitecture = Architecture<
    K1K2Noise,
    RepetitionCode,
    RepetitionInstructionSet,
    ToffoliTable,
    RepetitionLayout,
>;

impl<N, C, I, F, L> Architecture<N, C, I, F, L>
where
    N: NoiseModel,
    C: Code,
    I: InstructionSet,
    F: FactoryModel<N, C>,
    L: Layout<C>,
{
    /// Logical cost of `block` with the gate costs of this architecture.
    pub fn logical_cost(&self, block: &dyn Block) -> LogicalCost {
        block.cost(&self.instructions)
    }

    /// Factories that produce magic states of type `state`.
    ///
    /// # Errors
    /// [`EstimationError::Model`] if the factory model refuses the noise or
    /// the type.
    pub fn factories(
        &self,
        state: MagicStateType,
    ) -> Result<Vec<Factory<C::Parameter>>, EstimationError> {
        self.factories
            .factories(&self.noise, &self.code, state)
            .map_err(EstimationError::Model)
    }

    /// Physical resources of `cost` with a fixed code parameter and fixed
    /// factories, given as `(factory, copies)`.
    ///
    /// The number of logical cycles is the larger of the logical depth and of
    /// the cycles needed to produce the magic states.
    ///
    /// # Errors
    /// - [`EstimationError::MissingFactory`] if no factory produces a magic
    ///   state type of `cost`.
    /// - [`EstimationError::DuplicateFactory`] if two factories produce the
    ///   same magic state type.
    ///
    /// # Panics
    /// If a factory has zero copies.
    pub fn evaluate(
        &self,
        cost: &LogicalCost,
        code_parameter: C::Parameter,
        factories: Vec<(Factory<C::Parameter>, u64)>,
    ) -> Result<Estimate<C::Parameter>, EstimationError> {
        let logical_cycle_time_ns = self
            .code
            .logical_cycle_time_ns(&self.noise, &code_parameter);

        let mut num_cycles = ceil_to_u64(cost.depth);
        let mut magic_state_error = 0.0;
        let mut factory_parts = Vec::with_capacity(factories.len());
        for (factory, copies) in factories {
            assert!(copies > 0, "a factory needs at least one copy");
            if factory_parts
                .iter()
                .any(|p: &FactoryPart<C::Parameter>| p.factory.state == factory.state)
            {
                return Err(EstimationError::DuplicateFactory(factory.state));
            }
            let num_states = cost.magic_states.get(factory.state);
            let runs = num_states.div_ceil(copies * factory.output_states);
            let cycles = (runs * factory.duration_ns).div_ceil(logical_cycle_time_ns);
            num_cycles = num_cycles.max(cycles);
            magic_state_error += to_f64(num_states) * factory.error_probability;
            factory_parts.push(FactoryPart {
                factory,
                copies,
                runs,
            });
        }
        if let Some((state, _)) = cost
            .magic_states
            .iter()
            .find(|&(state, _)| factory_parts.iter().all(|p| p.factory.state != state))
        {
            return Err(EstimationError::MissingFactory(state));
        }

        let logical_qubits = self.layout.logical_qubits(cost.qubits);
        let patches = logical_qubits.div_ceil(self.code.logical_qubits(&code_parameter));
        let logical_error = self
            .code
            .logical_error_rate(&self.noise, &code_parameter)
            .scaled(to_f64(num_cycles * patches));
        let physical_qubits =
            self.layout
                .physical_qubits(&self.code, &code_parameter, cost.qubits, &factory_parts);

        Ok(Estimate {
            code_parameter,
            factory_parts,
            logical_qubits,
            num_cycles,
            logical_cycle_time_ns,
            physical_qubits,
            logical_error,
            magic_state_error,
        })
    }

    /// Estimates the physical resources to run `block` within `budget`.
    ///
    /// Without `max_physical_qubits`, returns the estimate chosen by the
    /// heuristic of the Microsoft resource estimator. With
    /// `max_physical_qubits`, or for an algorithm without magic states,
    /// returns the fastest estimate of [`Self::frontier`] under the same cap.
    /// This estimate can use more qubits than the one without a cap, even
    /// when the cap is larger than both.
    ///
    /// # Errors
    /// Same as [`Self::frontier`], and [`EstimationError::Heuristic`] if the
    /// heuristic fails.
    pub fn estimate(
        &self,
        block: &dyn Block,
        budget: &ErrorBudget,
        max_physical_qubits: Option<u64>,
    ) -> Result<Estimate<C::Parameter>, EstimationError> {
        let cost = self.logical_cost(block);
        if max_physical_qubits.is_none() && !cost.magic_states.is_empty() {
            return heuristic::estimate(self, &cost, budget);
        }
        let mut frontier = search::frontier(self, &cost, budget, max_physical_qubits)?;
        let fastest = fastest_index(&frontier).expect("frontier is not empty");
        Ok(frontier.swap_remove(fastest))
    }

    /// Builds the Pareto frontier of estimates for `block` within `budget`,
    /// sorted by decreasing number of physical qubits.
    ///
    /// Searches all combinations of:
    /// - code parameter,
    /// - factory,
    /// - number of factory copies.
    ///
    /// Keeps the estimates that are Pareto-optimal for physical qubits and
    /// runtime.
    /// With `max_physical_qubits`, keeps only the estimates with at most that
    /// many physical qubits.
    ///
    /// Each estimate has fewer physical qubits and a longer runtime than the
    /// one before it.
    ///
    /// # Errors
    /// - [`EstimationError::Model`] if a model refuses the inputs.
    /// - [`EstimationError::NoResources`] if `block` has no gate.
    /// - [`EstimationError::SeveralMagicStateTypes`] if `block` uses more
    ///   than one type of magic state.
    /// - [`EstimationError::LogicalBudgetTooSmall`],
    ///   [`EstimationError::MagicStateBudgetTooSmall`] or
    ///   [`EstimationError::NoEstimate`] if no estimate meets `budget`.
    /// - [`EstimationError::MaxPhysicalQubitsTooSmall`] if no estimate fits
    ///   within `max_physical_qubits`.
    pub fn frontier(
        &self,
        block: &dyn Block,
        budget: &ErrorBudget,
        max_physical_qubits: Option<u64>,
    ) -> Result<Vec<Estimate<C::Parameter>>, EstimationError> {
        search::frontier(self, &self.logical_cost(block), budget, max_physical_qubits)
    }
}
