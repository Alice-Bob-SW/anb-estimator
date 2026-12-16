//! Logical cost of algorithms and of their building blocks.
//!
//! A [`Block`] is a part of an algorithm. Its [`LogicalCost`] depends only on
//! the [`InstructionSet`] of the code, not on the code parameters. Blocks
//! compose in time with [`Seq`] and [`Repeat`], and in space with [`Par`].

use std::collections::BTreeMap;

use crate::instructions::InstructionSet;

/// Type of a magic state consumed by a logical gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MagicStateType {
    /// Toffoli magic state, consumed by a CCX gate.
    Toffoli,
}

/// Number of magic states of each type.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MagicStates(BTreeMap<MagicStateType, u64>);

impl MagicStates {
    /// No magic state.
    #[must_use]
    pub fn none() -> Self {
        Self::default()
    }

    /// `count` magic states of type `state`.
    #[must_use]
    pub fn of(state: MagicStateType, count: u64) -> Self {
        let mut states = Self::none();
        states.add(state, count);
        states
    }

    /// Adds `count` magic states of type `state`.
    pub fn add(&mut self, state: MagicStateType, count: u64) {
        if count > 0 {
            *self.0.entry(state).or_default() += count;
        }
    }

    /// Number of magic states of type `state`.
    #[must_use]
    pub fn get(&self, state: MagicStateType) -> u64 {
        self.0.get(&state).copied().unwrap_or_default()
    }

    /// Types with at least one magic state, and their counts.
    pub fn iter(&self) -> impl Iterator<Item = (MagicStateType, u64)> + '_ {
        self.0.iter().map(|(&state, &count)| (state, count))
    }

    /// Whether there is no magic state.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// All counts multiplied by `factor`.
    #[must_use]
    pub fn times(&self, factor: u64) -> Self {
        let mut states = Self::none();
        for (state, count) in self.iter() {
            states.add(state, count * factor);
        }
        states
    }

    /// Sum of both counts, type by type.
    #[must_use]
    pub fn plus(&self, other: &Self) -> Self {
        let mut states = self.clone();
        for (state, count) in other.iter() {
            states.add(state, count);
        }
        states
    }
}

/// Logical resources of an algorithm or of a block, before layout.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LogicalCost {
    /// Number of logical qubits, routing excluded.
    pub qubits: u64,
    /// Logical depth, in logical cycles.
    pub depth: f64,
    /// Magic states consumed.
    pub magic_states: MagicStates,
}

/// Part of an algorithm with a known logical cost.
pub trait Block {
    /// Logical cost of the block with the gate costs of `instructions`.
    fn cost(&self, instructions: &dyn InstructionSet) -> LogicalCost;
}

/// Blocks that run one after the other. They reuse the same qubits.
pub struct Seq(pub Vec<Box<dyn Block>>);

impl Block for Seq {
    fn cost(&self, instructions: &dyn InstructionSet) -> LogicalCost {
        self.0.iter().map(|block| block.cost(instructions)).fold(
            LogicalCost::default(),
            |total, cost| LogicalCost {
                qubits: total.qubits.max(cost.qubits),
                depth: total.depth + cost.depth,
                magic_states: total.magic_states.plus(&cost.magic_states),
            },
        )
    }
}

/// Blocks that run at the same time, on separate qubits.
pub struct Par(pub Vec<Box<dyn Block>>);

impl Block for Par {
    fn cost(&self, instructions: &dyn InstructionSet) -> LogicalCost {
        self.0.iter().map(|block| block.cost(instructions)).fold(
            LogicalCost::default(),
            |total, cost| LogicalCost {
                qubits: total.qubits + cost.qubits,
                depth: total.depth.max(cost.depth),
                magic_states: total.magic_states.plus(&cost.magic_states),
            },
        )
    }
}

/// A block repeated a number of times, one run after the other.
pub struct Repeat(pub u64, pub Box<dyn Block>);

impl Block for Repeat {
    fn cost(&self, instructions: &dyn InstructionSet) -> LogicalCost {
        let cost = self.1.cost(instructions);
        LogicalCost {
            qubits: cost.qubits,
            depth: cost.depth * crate::num::to_f64(self.0),
            magic_states: cost.magic_states.times(self.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        gates::{Gate, GateCounts},
        instructions::RepetitionInstructionSet,
    };

    fn block(qubits: u64, cx: u64, ccx: u64) -> Box<dyn Block> {
        Box::new(
            GateCounts::new(qubits)
                .with(Gate::Cx, cx)
                .with(Gate::Ccx, ccx),
        )
    }

    #[test]
    fn seq_reuses_qubits_and_adds_depth() {
        let cost = Seq(vec![block(10, 10, 1), block(4, 0, 2)]).cost(&RepetitionInstructionSet);
        assert_eq!(cost.qubits, 10);
        assert!((cost.depth - (22.0 + 3.0 * 10.1)).abs() < 1e-9);
        assert_eq!(cost.magic_states.get(MagicStateType::Toffoli), 3);
    }

    #[test]
    fn par_adds_qubits_and_keeps_longest_depth() {
        let cost = Par(vec![block(10, 10, 1), block(4, 0, 2)]).cost(&RepetitionInstructionSet);
        assert_eq!(cost.qubits, 14);
        assert!((cost.depth - 32.1).abs() < 1e-9);
        assert_eq!(cost.magic_states.get(MagicStateType::Toffoli), 3);
    }

    #[test]
    fn repeat_multiplies_depth_and_magic_states() {
        let cost = Repeat(5, block(10, 10, 1)).cost(&RepetitionInstructionSet);
        assert_eq!(cost.qubits, 10);
        assert!((cost.depth - 5.0 * 32.1).abs() < 1e-9);
        assert_eq!(cost.magic_states.get(MagicStateType::Toffoli), 5);
    }

    #[test]
    fn magic_states_skip_zero_counts() {
        let states = MagicStates::of(MagicStateType::Toffoli, 0);
        assert!(states.is_empty());
    }
}
