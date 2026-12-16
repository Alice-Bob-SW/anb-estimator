#![warn(missing_docs)]
//! Resource estimator for a cat-based quantum processor.
//!
//! The estimation is split into layers:
//! - an algorithm is made of [`Block`]s, such as [`GateCounts`], composed with
//!   [`Seq`], [`Par`] and [`Repeat`],
//! - blocks give a [`LogicalCost`] from the gate costs of an
//!   [`InstructionSet`],
//! - an [`Architecture`] turns the logical cost into an [`Estimate`] of the
//!   physical resources.
//!
//! An architecture has one model for each part of the machine. Each model is
//! a trait, so it can be replaced:
//! - [`NoiseModel`]: noise of the physical cat qubits,
//! - [`Code`]: error correction code,
//! - [`InstructionSet`]: cost of the logical gates on the code,
//! - [`FactoryModel`]: magic state factories,
//! - [`Layout`]: placement of the qubits and factories, routing included.
//!
//! [`RepetitionArchitecture`] uses the models of É. Gouzien et al.
//! ([arXiv:2302.06639](https://arxiv.org/abs/2302.06639)):
//! - κ₁/κ₂ = 1e-5 and 1/κ₂ = 100 ns,
//! - repetition code,
//! - Toffoli magic states prepared by fault-tolerant measurement,
//! - simplified gate costs:
//!   - 1-qubit gates are free,
//!   - CY and CZ cost one CX,
//!   - there is no parallelism.
//!
//! An estimate gives:
//! - the number of physical cat qubits and the runtime,
//! - the total error probability,
//! - the code distance and |α|² of the algorithm qubits and of the factories,
//! - the number of factories.
//!
//! *Author: Mathias Soeken*

pub use architecture::{Architecture, RepetitionArchitecture};
pub use blocks::{Block, LogicalCost, MagicStateType, MagicStates, Par, Repeat, Seq};
pub use code::{Code, CodeParameter, LogicalErrorRate, RepetitionCode};
pub use estimate::{ErrorBudget, Estimate, EstimationError, FactoryPart, make_budget};
pub use factories::{Factory, FactoryModel, ToffoliTable};
pub use gates::{Gate, GateCounts};
pub use instructions::{GateCost, InstructionSet, RepetitionInstructionSet};
pub use layout::{Layout, RepetitionLayout};
pub use noise::{K1K2Noise, NoiseModel};
#[cfg(any(feature = "cli", feature = "python"))]
pub use report::{
    EstimatesReport, FORMAT_VERSION, FullResults, LogicalCounts, MachineParameters, Resources,
};

pub mod architecture;
pub mod blocks;
pub mod code;
pub mod estimate;
pub mod factories;
pub mod gates;
pub mod instructions;
pub mod layout;
pub mod noise;
#[cfg(any(feature = "cli", feature = "python"))]
pub mod report;

mod heuristic;
mod num;
mod search;

#[cfg(feature = "cli")]
pub mod cli;

// Only compile the Python module when the "python" feature is enabled.
#[cfg(feature = "python")]
mod python;
