//! Physical resource estimates and their inputs.

use crate::{blocks::MagicStateType, code::LogicalErrorRate, factories::Factory, num::to_f64};

/// Maximum probabilities of failure allowed for the algorithm, by source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ErrorBudget {
    /// Probability of at least one logical error on the algorithm qubits.
    pub logical: f64,
    /// Probability of at least one faulty magic state.
    pub magic_states: f64,
    /// Probability of at least one failed rotation synthesis.
    pub rotations: f64,
}

impl ErrorBudget {
    /// Budget split into its three sources.
    #[must_use]
    pub fn new(logical: f64, magic_states: f64, rotations: f64) -> Self {
        Self {
            logical,
            magic_states,
            rotations,
        }
    }

    /// Total budget `total`, split equally between logical errors and magic
    /// states, with no rotation budget.
    #[must_use]
    pub fn from_total(total: f64) -> Self {
        Self::new(total * 0.5, total * 0.5, 0.0)
    }
}

impl Default for ErrorBudget {
    /// Total budget 0.333.
    fn default() -> Self {
        Self::from_total(0.333)
    }
}

/// Builds an [`ErrorBudget`] from either a total error or a split budget
/// `(logical, magic_states, rotations)`. With neither, returns the default
/// budget.
///
/// # Errors
/// If both are given.
pub fn make_budget(
    error_total: Option<f64>,
    error_budget: Option<(f64, f64, f64)>,
) -> Result<ErrorBudget, &'static str> {
    match (error_total, error_budget) {
        (Some(total), None) => Ok(ErrorBudget::from_total(total)),
        (None, Some((logical, magic_states, rotations))) => {
            Ok(ErrorBudget::new(logical, magic_states, rotations))
        }
        (None, None) => Ok(ErrorBudget::default()),
        (Some(_), Some(_)) => Err("Provide either error_total or error_budget, not both."),
    }
}

/// Copies of one factory, and the number of times each copy runs.
#[derive(Clone, Debug, PartialEq)]
pub struct FactoryPart<P> {
    /// The factory.
    pub factory: Factory<P>,
    /// Number of copies of the factory.
    pub copies: u64,
    /// Number of runs of each copy.
    pub runs: u64,
}

impl<P> FactoryPart<P> {
    /// Number of physical qubits of all copies.
    #[must_use]
    pub fn physical_qubits(&self) -> u64 {
        self.copies * self.factory.physical_qubits
    }
}

/// Physical resources to run an algorithm with fixed code parameter and
/// factories.
#[derive(Clone, Debug, PartialEq)]
pub struct Estimate<P> {
    /// Code parameter of the algorithm qubits.
    pub code_parameter: P,
    /// Factories, one part for each type of magic state.
    pub factory_parts: Vec<FactoryPart<P>>,
    /// Number of logical qubits, routing included.
    pub logical_qubits: u64,
    /// Number of logical cycles.
    pub num_cycles: u64,
    /// Duration of one logical cycle, in ns.
    pub logical_cycle_time_ns: u64,
    /// Number of physical qubits, routing included.
    pub physical_qubits: u64,
    /// Probability of a logical error on the algorithm qubits, to first order.
    pub logical_error: LogicalErrorRate,
    /// Probability of a faulty magic state, to first order.
    pub magic_state_error: f64,
}

impl<P> Estimate<P> {
    /// Runtime, in ns.
    #[must_use]
    pub fn runtime_ns(&self) -> u64 {
        self.num_cycles * self.logical_cycle_time_ns
    }

    /// Probability that the computation fails, to first order: logical errors
    /// plus faulty magic states.
    #[must_use]
    pub fn total_error(&self) -> f64 {
        self.logical_error.total() + self.magic_state_error
    }

    /// Number of physical qubits in the factories.
    #[must_use]
    pub fn factory_physical_qubits(&self) -> u64 {
        self.factory_parts
            .iter()
            .map(FactoryPart::physical_qubits)
            .sum()
    }

    /// Fraction of physical qubits in the factories, in \[0, 1\].
    #[must_use]
    pub fn factory_fraction(&self) -> f64 {
        to_f64(self.factory_physical_qubits()) / to_f64(self.physical_qubits)
    }

    /// Factory part for magic states of type `state`, if any.
    #[must_use]
    pub fn factory_part(&self, state: MagicStateType) -> Option<&FactoryPart<P>> {
        self.factory_parts
            .iter()
            .find(|part| part.factory.state == state)
    }
}

/// Index of the fastest estimate. Ties go to the estimate with fewer physical
/// qubits.
pub(crate) fn fastest_index<P>(estimates: &[Estimate<P>]) -> Option<usize> {
    estimates
        .iter()
        .enumerate()
        .min_by_key(|(_, e)| (e.runtime_ns(), e.physical_qubits))
        .map(|(i, _)| i)
}

/// Error returned by the estimation.
#[derive(Debug)]
pub enum EstimationError {
    /// A model refused the inputs.
    Model(String),
    /// The algorithm has no gate.
    NoResources,
    /// The algorithm uses magic states of several types. The search supports
    /// one type only.
    SeveralMagicStateTypes,
    /// The factories given to an estimate do not cover a magic state type.
    MissingFactory(MagicStateType),
    /// Several factories given to an estimate produce the same magic state
    /// type.
    DuplicateFactory(MagicStateType),
    /// No code parameter meets the logical error budget.
    LogicalBudgetTooSmall,
    /// No factory meets the magic state error budget.
    MagicStateBudgetTooSmall,
    /// No combination of code parameter and factories meets the error budget.
    NoEstimate,
    /// The heuristic of the Microsoft resource estimator failed.
    Heuristic(String),
    /// No estimate fits within the physical qubit cap.
    MaxPhysicalQubitsTooSmall {
        /// Requested cap.
        max_physical_qubits: u64,
        /// Physical qubit count of the smallest estimate found, if any.
        min_physical_qubits: Option<u64>,
    },
}

impl std::fmt::Display for EstimationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Model(message) | Self::Heuristic(message) => write!(f, "{message}"),
            Self::NoResources => write!(f, "the algorithm has no gate"),
            Self::SeveralMagicStateTypes => {
                write!(f, "the algorithm uses several types of magic states")
            }
            Self::MissingFactory(state) => write!(f, "no factory for {state:?} magic states"),
            Self::DuplicateFactory(state) => {
                write!(f, "several factories for {state:?} magic states")
            }
            Self::LogicalBudgetTooSmall => {
                write!(f, "no code parameter meets the logical error budget")
            }
            Self::MagicStateBudgetTooSmall => {
                write!(f, "no factory meets the magic state error budget")
            }
            Self::NoEstimate => write!(
                f,
                "no combination of code parameter and factories meets the error budget"
            ),
            Self::MaxPhysicalQubitsTooSmall {
                max_physical_qubits,
                min_physical_qubits: Some(min),
            } => write!(
                f,
                "max physical qubits {max_physical_qubits} is too small: \
                 the smallest estimate needs {min} physical qubits"
            ),
            Self::MaxPhysicalQubitsTooSmall {
                max_physical_qubits,
                min_physical_qubits: None,
            } => write!(
                f,
                "max physical qubits {max_physical_qubits} is too small: no estimate found"
            ),
        }
    }
}

impl std::error::Error for EstimationError {}
