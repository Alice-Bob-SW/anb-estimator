//! Full search of the Pareto frontier of estimates.

use crate::{
    architecture::Architecture,
    blocks::{LogicalCost, MagicStates},
    code::Code,
    estimate::{ErrorBudget, Estimate, EstimationError},
    factories::{Factory, FactoryModel},
    instructions::InstructionSet,
    layout::Layout,
    noise::NoiseModel,
    num::{ceil_to_u64, to_f64},
};

/// One searched configuration, and its physical qubits and runtime.
struct Point {
    physical_qubits: u64,
    runtime_ns: u64,
    parameter_index: usize,
    factory: Option<(usize, u64)>,
}

/// Searches all combinations of:
/// - code parameter,
/// - factory,
/// - number of factory copies.
///
/// Returns the Pareto-optimal estimates of `cost` with at most
/// `max_physical_qubits` physical qubits, sorted by decreasing number of
/// physical qubits.
///
/// An estimate is valid if it meets both the logical error budget and the
/// magic state error budget. Among estimates with the same qubit count and
/// runtime, the first one in search order is kept, that is the one with the
/// smallest code parameter and the first factory.
pub(crate) fn frontier<N, C, I, F, L>(
    architecture: &Architecture<N, C, I, F, L>,
    cost: &LogicalCost,
    budget: &ErrorBudget,
    max_physical_qubits: Option<u64>,
) -> Result<Vec<Estimate<C::Parameter>>, EstimationError>
where
    N: NoiseModel,
    C: Code,
    I: InstructionSet,
    F: FactoryModel<N, C>,
    L: Layout<C>,
{
    let search = Search::new(architecture, cost, budget)?;
    let Some(max_physical_qubits) = max_physical_qubits else {
        return search.run(u64::MAX);
    };
    match search.run(max_physical_qubits) {
        Err(EstimationError::MaxPhysicalQubitsTooSmall { .. }) => {
            let min_physical_qubits = search
                .run(u64::MAX)?
                .last()
                .map(|estimate| estimate.physical_qubits);
            Err(EstimationError::MaxPhysicalQubitsTooSmall {
                max_physical_qubits,
                min_physical_qubits,
            })
        }
        result => result,
    }
}

/// Inputs of one search.
struct Search<'a, N, C: Code, I, F, L> {
    architecture: &'a Architecture<N, C, I, F, L>,
    cost: &'a LogicalCost,
    budget: &'a ErrorBudget,
    /// Magic states of the only type in `cost`, and the factories for it.
    magic_states: Option<(u64, Vec<Factory<C::Parameter>>)>,
}

impl<'a, N, C, I, F, L> Search<'a, N, C, I, F, L>
where
    N: NoiseModel,
    C: Code,
    I: InstructionSet,
    F: FactoryModel<N, C>,
    L: Layout<C>,
{
    fn new(
        architecture: &'a Architecture<N, C, I, F, L>,
        cost: &'a LogicalCost,
        budget: &'a ErrorBudget,
    ) -> Result<Self, EstimationError> {
        let mut types = cost.magic_states.iter();
        let magic_states = match (types.next(), types.next()) {
            (None, _) if cost.depth <= 0.0 => return Err(EstimationError::NoResources),
            (None, _) => None,
            (Some((state, count)), None) => Some((count, architecture.factories(state)?)),
            (Some(_), Some(_)) => return Err(EstimationError::SeveralMagicStateTypes),
        };
        Ok(Self {
            architecture,
            cost,
            budget,
            magic_states,
        })
    }

    /// Returns the frontier, or the reason why it is empty.
    fn run(
        &self,
        max_physical_qubits: u64,
    ) -> Result<Vec<Estimate<C::Parameter>>, EstimationError> {
        let parameters: Vec<_> = self.architecture.code.parameters().collect();
        let min_cycles = ceil_to_u64(self.cost.depth);

        let mut logical_budget_met = false;
        let mut points = Vec::new();
        for (parameter_index, parameter) in parameters.iter().enumerate() {
            let at_min_cycles = self.evaluate(parameter, None)?;
            if at_min_cycles.logical_error.total() > self.budget.logical {
                continue;
            }
            logical_budget_met = true;

            let Some((num_states, factories)) = &self.magic_states else {
                if at_min_cycles.physical_qubits <= max_physical_qubits {
                    points.push(Point {
                        physical_qubits: at_min_cycles.physical_qubits,
                        runtime_ns: at_min_cycles.runtime_ns(),
                        parameter_index,
                        factory: None,
                    });
                }
                continue;
            };

            for (factory_index, factory) in factories.iter().enumerate() {
                if to_f64(*num_states) * factory.error_probability > self.budget.magic_states {
                    continue;
                }
                // More factories add qubits and never add cycles. Only factory
                // counts that reduce the number of factory runs can be faster.
                let mut copies = 1;
                loop {
                    let estimate = self.evaluate(parameter, Some((factory, copies)))?;
                    if estimate.physical_qubits > max_physical_qubits {
                        break;
                    }
                    if estimate.logical_error.total() <= self.budget.logical {
                        points.push(Point {
                            physical_qubits: estimate.physical_qubits,
                            runtime_ns: estimate.runtime_ns(),
                            parameter_index,
                            factory: Some((factory_index, copies)),
                        });
                    }
                    let runs = estimate.factory_parts[0].runs;
                    if runs <= 1 || estimate.num_cycles <= min_cycles {
                        break;
                    }
                    // Smallest factory count with at most `runs - 1` runs.
                    copies = num_states.div_ceil((runs - 1) * factory.output_states);
                }
            }
        }

        if points.is_empty() {
            let magic_budget_met =
                self.magic_states
                    .as_ref()
                    .is_none_or(|(num_states, factories)| {
                        factories.iter().any(|f| {
                            to_f64(*num_states) * f.error_probability <= self.budget.magic_states
                        })
                    });
            return Err(if !logical_budget_met {
                EstimationError::LogicalBudgetTooSmall
            } else if !magic_budget_met {
                EstimationError::MagicStateBudgetTooSmall
            } else if max_physical_qubits < u64::MAX {
                EstimationError::MaxPhysicalQubitsTooSmall {
                    max_physical_qubits,
                    min_physical_qubits: None,
                }
            } else {
                EstimationError::NoEstimate
            });
        }

        // Stable sort, so ties keep the search order.
        points.sort_by_key(|p| (p.physical_qubits, p.runtime_ns));
        let mut frontier = Vec::new();
        let mut best_runtime = u64::MAX;
        for point in points {
            if point.runtime_ns < best_runtime {
                best_runtime = point.runtime_ns;
                let factory = point.factory.map(|(factory_index, copies)| {
                    let (_, factories) = self.magic_states.as_ref().expect("point has a factory");
                    (&factories[factory_index], copies)
                });
                frontier.push(self.evaluate(&parameters[point.parameter_index], factory)?);
            }
        }
        frontier.reverse();
        Ok(frontier)
    }

    /// Estimate with `parameter` and, if any, `copies` of `factory`. Without
    /// a factory, the magic states are ignored and the estimate runs for the
    /// logical depth.
    fn evaluate(
        &self,
        parameter: &C::Parameter,
        factory: Option<(&Factory<C::Parameter>, u64)>,
    ) -> Result<Estimate<C::Parameter>, EstimationError> {
        match factory {
            Some((factory, copies)) => self.architecture.evaluate(
                self.cost,
                parameter.clone(),
                vec![(factory.clone(), copies)],
            ),
            None => self.architecture.evaluate(
                &LogicalCost {
                    magic_states: MagicStates::none(),
                    ..self.cost.clone()
                },
                parameter.clone(),
                vec![],
            ),
        }
    }
}
