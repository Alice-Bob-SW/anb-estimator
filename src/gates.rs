//! Logical gate counts, entered directly or read from a Q# program.

use std::{collections::BTreeMap, fs::read_to_string, path::Path};

use num_bigint::BigUint;
use num_complex::Complex;
use qsc::{
    Backend, LanguageFeatures, SourceMap, TargetCapabilityFlags,
    interpret::{GenericReceiver, Interpreter},
};

use crate::{
    blocks::{Block, LogicalCost},
    instructions::InstructionSet,
    num::to_f64,
};

/// Logical gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Gate {
    /// Controlled X.
    Cx,
    /// Controlled Y.
    Cy,
    /// Controlled Z.
    Cz,
    /// Swap of two qubits.
    Swap,
    /// Toffoli (doubly controlled X).
    Ccx,
    /// Hadamard.
    H,
    /// Phase gate S.
    S,
    /// Adjoint of the phase gate S.
    SAdj,
    /// Pauli X.
    X,
    /// Pauli Y.
    Y,
    /// Pauli Z.
    Z,
    /// Measurement in the Z basis.
    Measure,
    /// Reset to |0⟩.
    Reset,
}

/// Number of logical qubits and of each logical gate, with no parallelism.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct GateCounts {
    qubits: u64,
    gates: BTreeMap<Gate, u64>,
}

impl GateCounts {
    /// `qubits` logical qubits and no gate.
    pub fn new(qubits: u64) -> Self {
        Self {
            qubits,
            gates: BTreeMap::new(),
        }
    }

    /// Adds `count` gates `gate`.
    pub fn with(mut self, gate: Gate, count: u64) -> Self {
        self.add(gate, count);
        self
    }

    /// Adds `count` gates `gate`.
    pub fn add(&mut self, gate: Gate, count: u64) {
        if count > 0 {
            *self.gates.entry(gate).or_default() += count;
        }
    }

    /// Number of logical qubits.
    #[must_use]
    pub fn qubits(&self) -> u64 {
        self.qubits
    }

    /// Number of gates `gate`.
    #[must_use]
    pub fn count(&self, gate: Gate) -> u64 {
        self.gates.get(&gate).copied().unwrap_or_default()
    }

    /// Counts the logical qubits and gates of the entry point of a Q# file.
    pub fn from_qsharp(filename: impl AsRef<Path>) -> Result<Self, String> {
        let content = read_to_string(filename).map_err(|_| String::from("Cannot read filename"))?;

        let sources = SourceMap::new([("source".into(), content.into())], None);

        let (std_id, store) = qsc::compile::package_store_with_stdlib(TargetCapabilityFlags::all());
        let mut interpreter = Interpreter::new(
            sources,
            qsc::PackageType::Exe,
            TargetCapabilityFlags::all(),
            LanguageFeatures::default(),
            store,
            &[(std_id, None)],
        )
        .map_err(|_| String::from("Cannot create interpreter"))?;

        let mut counter = QsharpCounter::default();
        let mut stdout = std::io::stdout();
        let mut out = GenericReceiver::new(&mut stdout);

        interpreter
            .eval_entry_with_sim(&mut counter, &mut out)
            .map_err(|_| String::from("Cannot estimate Q# code"))?;

        Ok(counter.counts)
    }
}

impl Block for GateCounts {
    /// Gates run one after the other: the depth is the sum of the gate
    /// durations.
    fn cost(&self, instructions: &dyn InstructionSet) -> LogicalCost {
        let mut cost = LogicalCost {
            qubits: self.qubits,
            ..LogicalCost::default()
        };
        for (&gate, &count) in &self.gates {
            let gate_cost = instructions.cost(gate);
            cost.depth += to_f64(count) * gate_cost.cycles;
            cost.magic_states = cost.magic_states.plus(&gate_cost.magic_states.times(count));
        }
        cost
    }
}

/// Q# simulator backend that counts gates and qubits instead of simulating
/// them. Released qubits are reused.
#[derive(Default)]
struct QsharpCounter {
    counts: GateCounts,
    free_qubits: Vec<usize>,
}

impl Backend for QsharpCounter {
    type ResultType = bool;

    fn ccx(&mut self, _ctl0: usize, _ctl1: usize, _q: usize) {
        self.counts.add(Gate::Ccx, 1);
    }

    fn cx(&mut self, _ctl: usize, _q: usize) {
        self.counts.add(Gate::Cx, 1);
    }

    fn cy(&mut self, _ctl: usize, _q: usize) {
        self.counts.add(Gate::Cy, 1);
    }

    fn cz(&mut self, _ctl: usize, _q: usize) {
        self.counts.add(Gate::Cz, 1);
    }

    fn h(&mut self, _q: usize) {
        self.counts.add(Gate::H, 1);
    }

    fn m(&mut self, _q: usize) -> Self::ResultType {
        self.counts.add(Gate::Measure, 1);
        false
    }

    fn mresetz(&mut self, _q: usize) -> Self::ResultType {
        self.counts.add(Gate::Measure, 1);
        self.counts.add(Gate::Reset, 1);
        false
    }

    fn reset(&mut self, _q: usize) {
        self.counts.add(Gate::Reset, 1);
    }

    fn sadj(&mut self, _q: usize) {
        self.counts.add(Gate::SAdj, 1);
    }

    fn s(&mut self, _q: usize) {
        self.counts.add(Gate::S, 1);
    }

    fn swap(&mut self, _q0: usize, _q1: usize) {
        self.counts.add(Gate::Swap, 1);
    }

    fn x(&mut self, _q: usize) {
        self.counts.add(Gate::X, 1);
    }

    fn y(&mut self, _q: usize) {
        self.counts.add(Gate::Y, 1);
    }

    fn z(&mut self, _q: usize) {
        self.counts.add(Gate::Z, 1);
    }

    fn qubit_allocate(&mut self) -> usize {
        if let Some(qubit) = self.free_qubits.pop() {
            qubit
        } else {
            let qubit = self.counts.qubits;
            self.counts.qubits += 1;
            usize::try_from(qubit).expect("qubit is too large")
        }
    }

    fn qubit_release(&mut self, q: usize) -> bool {
        self.free_qubits.push(q);
        true
    }

    fn capture_quantum_state(&mut self) -> (Vec<(BigUint, Complex<f64>)>, usize) {
        (vec![], 0)
    }

    fn qubit_is_zero(&mut self, _q: usize) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{blocks::MagicStateType, instructions::RepetitionInstructionSet};

    #[test]
    /// 2.2 cycles per CX, 10.1 cycles per CCX (arXiv:2302.06639, Fig. 27,
    /// Fig. 33).
    fn depth_is_2_2_per_cx_plus_10_1_per_ccx() {
        let cases: [(u64, u64, f64); 4] =
            [(0, 0, 0.0), (10, 0, 22.0), (0, 10, 101.0), (10, 5, 72.5)];

        for (cx, ccx, expected) in cases {
            let cost = GateCounts::new(0)
                .with(Gate::Cx, cx)
                .with(Gate::Ccx, ccx)
                .cost(&RepetitionInstructionSet);
            assert!((cost.depth - expected).abs() < 1e-9, "{cx} CX, {ccx} CCX");
            assert_eq!(cost.magic_states.get(MagicStateType::Toffoli), ccx);
        }
    }

    #[test]
    /// Mirrors the README's "Supported gates and their costs" table.
    fn qsharp_gates_cost_as_in_readme_table() {
        let mut counter = QsharpCounter::default();

        let q0 = counter.qubit_allocate();
        let q1 = counter.qubit_allocate();
        let q2 = counter.qubit_allocate();

        counter.ccx(q0, q1, q2);
        counter.cx(q0, q1);
        counter.cy(q0, q1);
        counter.cz(q0, q1);
        counter.swap(q0, q1);
        counter.x(q0);
        counter.y(q0);
        counter.z(q0);
        counter.h(q0);
        counter.sadj(q0);
        counter.s(q0);
        let _ = counter.m(q0);
        let _ = counter.mresetz(q0);
        counter.reset(q0);

        let cost = counter.counts.cost(&RepetitionInstructionSet);
        assert_eq!(cost.qubits, 3);
        assert_eq!(cost.magic_states.get(MagicStateType::Toffoli), 1);
        // cx + cy + cz (1 each) + swap (3) = 6 CX, and 1 CCX
        assert!((cost.depth - (6.0 * 2.2 + 10.1)).abs() < 1e-9);
    }

    #[test]
    fn qubit_allocate_reuses_released_qubits() {
        let mut counter = QsharpCounter::default();
        let q0 = counter.qubit_allocate();
        counter.qubit_release(q0);
        let q1 = counter.qubit_allocate();

        assert_eq!(q0, q1);
        assert_eq!(counter.counts.qubits(), 1);
    }
}
