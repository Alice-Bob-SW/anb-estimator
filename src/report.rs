//! Plain summary of an estimate, for the CLI and the Python bindings.

use std::fmt::Display;

#[cfg(feature = "python")]
use pyo3::pyclass;

use crate::{blocks::MagicStateType, code::CodeParameter, estimate::Estimate, num::to_f64};

/// Plain snapshot of an [`Estimate`] on the repetition code, shared by the
/// CLI's JSON/text output and the Python bindings.
#[cfg_attr(feature = "python", pyclass(frozen, get_all, skip_from_py_object, str))]
#[derive(Clone, Debug, serde::Serialize)]
pub struct EstimatesReport {
    /// Number of physical qubits, routing qubits included.
    pub physical_qubits: u64,
    /// Runtime, in seconds.
    pub runtime_seconds: f64,
    /// Runtime, in hours.
    pub runtime_hours: f64,
    /// Total error probability of the computation.
    pub total_error: f64,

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

    /// Fraction of physical qubits allocated to the Toffoli factories, in percent.
    pub factory_fraction_percent: f64,
    /// Fraction of physical qubits allocated to the Toffoli factories, in \[0, 1\].
    pub factory_fraction: f64,
}

impl From<&Estimate<CodeParameter>> for EstimatesReport {
    fn from(e: &Estimate<CodeParameter>) -> Self {
        let toffoli = e.factory_part(MagicStateType::Toffoli);
        let runtime_seconds = to_f64(e.runtime_ns()) / 1e9;

        Self {
            physical_qubits: e.physical_qubits,
            runtime_seconds,
            runtime_hours: runtime_seconds / 3600.0,
            total_error: e.total_error(),
            code_distance: e.code_parameter.distance,
            code_alpha2: e.code_parameter.alpha_sq,
            factories: toffoli.map_or(0, |part| part.copies),
            factories_distance: toffoli.map(|part| part.factory.code_parameter.distance),
            factories_alpha2: toffoli.map(|part| part.factory.code_parameter.alpha_sq),
            factory_fraction_percent: e.factory_fraction() * 100.0,
            factory_fraction: e.factory_fraction(),
        }
    }
}

impl Display for EstimatesReport {
    /// Print the final estimates.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f)?;
        writeln!(f, "─────────────────────────────")?;
        writeln!(f, "# physical qubits:    {}", self.physical_qubits)?;
        writeln!(f, "runtime:             {:.2} hrs", self.runtime_hours)?;
        writeln!(f, "total error:         {:.5}", self.total_error)?;
        writeln!(f, "─────────────────────────────")?;
        writeln!(
            f,
            "code distance:       {} (|ɑ|² = {})",
            self.code_distance, self.code_alpha2
        )?;
        writeln!(f, "#factories:          {}", self.factories)?;
        match (self.factories_distance, self.factories_alpha2) {
            (Some(distance), Some(alpha2)) => {
                writeln!(f, "factories distance:  {distance} (|ɑ|² = {alpha2})")?;
            }
            _ => writeln!(f, "factories distance:  none")?,
        }
        writeln!(
            f,
            "factory fraction:    {:.2}%",
            self.factory_fraction_percent
        )?;
        writeln!(f, "─────────────────────────────")
    }
}
