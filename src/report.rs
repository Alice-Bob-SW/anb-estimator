//! Plain summary of the estimation, for the CLI and the Python bindings.
//!
//! [`FullResults`] is the output of one estimation call. Its JSON form has a
//! [`FORMAT_VERSION`]. A report separates:
//! - the machine parameters that the search chooses,
//! - the resources that these parameters need.

use std::fmt::Display;

#[cfg(feature = "python")]
use pyo3::pyclass;

use crate::{
    architecture::RepetitionArchitecture,
    blocks::MagicStateType,
    code::CodeParameter,
    estimate::{ErrorBudget, Estimate, EstimationError, fastest_index},
    gates::{Gate, GateCounts},
    num::to_f64,
};

/// Version of the JSON format of [`FullResults`]. It changes only when the
/// format changes.
pub const FORMAT_VERSION: u32 = 1;

/// Machine parameters that the search chooses.
#[cfg_attr(feature = "python", pyclass(frozen, get_all, skip_from_py_object))]
#[derive(Clone, Debug, serde::Serialize)]
pub struct MachineParameters {
    /// Code distance of the algorithm qubits.
    pub code_distance: u64,
    /// Average number of photons |α|² in each cat qubit of the algorithm
    /// qubits.
    pub code_alpha2: f64,
    /// Number of Toffoli factory copies (0 without Toffoli gates).
    pub factories: u64,
    /// Code distance used inside the Toffoli factories, if any.
    pub factories_distance: Option<u64>,
    /// Average number of photons |α|² in each cat qubit used in factories, if
    /// any.
    pub factories_alpha2: Option<f64>,
}

/// Resources that the machine parameters need.
#[cfg_attr(feature = "python", pyclass(frozen, get_all, skip_from_py_object))]
#[derive(Clone, Debug, serde::Serialize)]
pub struct Resources {
    /// Number of physical qubits, routing qubits included.
    pub physical_qubits: u64,
    /// Runtime, in seconds.
    pub runtime_seconds: f64,
    /// Runtime, in hours.
    pub runtime_hours: f64,
    /// Total error probability of the computation.
    pub total_error: f64,
    /// Fraction of physical qubits allocated to the Toffoli factories, in percent.
    pub factory_fraction_percent: f64,
    /// Fraction of physical qubits allocated to the Toffoli factories, in \[0, 1\].
    pub factory_fraction: f64,
}

/// Plain snapshot of an [`Estimate`] on the repetition code.
#[cfg_attr(feature = "python", pyclass(frozen, get_all, skip_from_py_object, str))]
#[derive(Clone, Debug, serde::Serialize)]
pub struct EstimatesReport {
    /// Machine parameters that the search chooses.
    pub parameters: MachineParameters,
    /// Resources that these parameters need.
    pub resources: Resources,
}

impl From<&Estimate<CodeParameter>> for EstimatesReport {
    fn from(e: &Estimate<CodeParameter>) -> Self {
        let toffoli = e.factory_part(MagicStateType::Toffoli);
        let runtime_seconds = to_f64(e.runtime_ns()) / 1e9;

        Self {
            parameters: MachineParameters {
                code_distance: e.code_parameter.distance,
                code_alpha2: e.code_parameter.alpha_sq,
                factories: toffoli.map_or(0, |part| part.copies),
                factories_distance: toffoli.map(|part| part.factory.code_parameter.distance),
                factories_alpha2: toffoli.map(|part| part.factory.code_parameter.alpha_sq),
            },
            resources: Resources {
                physical_qubits: e.physical_qubits,
                runtime_seconds,
                runtime_hours: runtime_seconds / 3600.0,
                total_error: e.total_error(),
                factory_fraction_percent: e.factory_fraction() * 100.0,
                factory_fraction: e.factory_fraction(),
            },
        }
    }
}

impl Display for EstimatesReport {
    /// Print the final estimates.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (r, p) = (&self.resources, &self.parameters);
        writeln!(f)?;
        writeln!(f, "─────────────────────────────")?;
        writeln!(f, "Resource estimates")?;
        writeln!(f, "# physical qubits:    {}", r.physical_qubits)?;
        writeln!(f, "runtime:             {:.2} hrs", r.runtime_hours)?;
        writeln!(f, "total error:         {:.5}", r.total_error)?;
        writeln!(f, "factory fraction:    {:.2}%", r.factory_fraction_percent)?;
        writeln!(f, "─────────────────────────────")?;
        writeln!(f, "Machine parameters")?;
        writeln!(
            f,
            "code distance:       {} (|ɑ|² = {})",
            p.code_distance, p.code_alpha2
        )?;
        writeln!(f, "#factories:          {}", p.factories)?;
        match (p.factories_distance, p.factories_alpha2) {
            (Some(distance), Some(alpha2)) => {
                writeln!(f, "factories distance:  {distance} (|ɑ|² = {alpha2})")?;
            }
            _ => writeln!(f, "factories distance:  none")?,
        }
        writeln!(f, "─────────────────────────────")
    }
}

/// Logical counts that the estimation used.
#[cfg_attr(feature = "python", pyclass(frozen, get_all, skip_from_py_object))]
#[derive(Clone, Debug, serde::Serialize)]
#[allow(clippy::struct_field_names)]
pub struct LogicalCounts {
    /// Number of algorithm logical qubits.
    pub qubit_count: u64,
    /// Number of logical CX-equivalent two-qubit gates: CX, CY and CZ count as
    /// one, SWAP counts as 3.
    pub cx_count: u64,
    /// Number of logical CCX (Toffoli) gates.
    pub ccx_count: u64,
}

impl From<&GateCounts> for LogicalCounts {
    fn from(c: &GateCounts) -> Self {
        Self {
            qubit_count: c.qubits(),
            cx_count: c.count(Gate::Cx)
                + c.count(Gate::Cy)
                + c.count(Gate::Cz)
                + 3 * c.count(Gate::Swap),
            ccx_count: c.count(Gate::Ccx),
        }
    }
}

/// Output of one estimation call: the chosen estimate, the frontier if asked
/// for, and the logical counts.
#[cfg_attr(feature = "python", pyclass(frozen, get_all, skip_from_py_object))]
#[derive(Clone, Debug, serde::Serialize)]
pub struct FullResults {
    /// Version of this format, [`FORMAT_VERSION`].
    pub format_version: u32,
    /// The chosen estimate.
    pub estimate: EstimatesReport,
    /// The Pareto frontier, sorted by decreasing number of physical qubits.
    pub frontier: Option<Vec<EstimatesReport>>,
    /// Logical counts of the algorithm.
    pub counts: LogicalCounts,
}

impl FullResults {
    /// Estimates `counts` within `budget` on [`RepetitionArchitecture`].
    ///
    /// The chosen estimate is the one of
    /// [`Architecture::estimate`](crate::Architecture::estimate). With
    /// `frontier`, also builds the frontier under the same cap.
    ///
    /// # Errors
    /// Same as [`Architecture::estimate`](crate::Architecture::estimate) and
    /// [`Architecture::frontier`](crate::Architecture::frontier).
    pub fn new(
        counts: &GateCounts,
        budget: &ErrorBudget,
        frontier: bool,
        max_physical_qubits: Option<u64>,
    ) -> Result<Self, EstimationError> {
        let architecture = RepetitionArchitecture::default();
        let (estimate, frontier) = if frontier {
            let frontier = architecture.frontier(counts, budget, max_physical_qubits)?;
            let estimate = if max_physical_qubits.is_some() {
                let fastest = fastest_index(&frontier).expect("frontier is not empty");
                EstimatesReport::from(&frontier[fastest])
            } else {
                EstimatesReport::from(&architecture.estimate(counts, budget, None)?)
            };
            (
                estimate,
                Some(frontier.iter().map(EstimatesReport::from).collect()),
            )
        } else {
            let estimate = architecture.estimate(counts, budget, max_physical_qubits)?;
            (EstimatesReport::from(&estimate), None)
        };

        Ok(Self {
            format_version: FORMAT_VERSION,
            estimate,
            frontier,
            counts: LogicalCounts::from(counts),
        })
    }
}
