#![warn(missing_docs)]
//! Estimate the resources required for an adder, the adder being specified by a
//! Q# file.

use anb_estimator::{ErrorBudget, EstimatesReport, GateCounts, RepetitionArchitecture};

/// Example of resource estimation from a Q# file.
fn main() -> Result<(), anyhow::Error> {
    let filename = format!("{}/qsharp/Adder.qs", env!("CARGO_MANIFEST_DIR"));

    let counts = GateCounts::from_qsharp(filename).map_err(anyhow::Error::msg)?;
    let budget = ErrorBudget::from_total(0.001);

    let result = RepetitionArchitecture::default().estimate(&counts, &budget, None)?;
    let report = EstimatesReport::from(&result);
    println!("Resource estimate from Q# code (ripple-carry adder):");
    println!("{report}");

    Ok(())
}
