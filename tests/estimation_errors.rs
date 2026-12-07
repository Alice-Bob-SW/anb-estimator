//! Checks the errors of the estimation, and algorithms without magic states.

use anb_estimator::{
    Block, CodeParameter, ErrorBudget, Estimate, EstimationError, Gate, GateCounts, MagicStateType,
    RepetitionArchitecture,
};

fn counts() -> GateCounts {
    GateCounts::new(40)
        .with(Gate::Cx, 10_000)
        .with(Gate::Ccx, 10_000)
}

/// Results of the uncapped estimate, the capped estimate and the frontier.
fn all_entry_points(
    block: &dyn Block,
    budget: &ErrorBudget,
) -> [Result<Vec<Estimate<CodeParameter>>, EstimationError>; 3] {
    let architecture = RepetitionArchitecture::default();
    [
        architecture.estimate(block, budget, None).map(|e| vec![e]),
        architecture
            .estimate(block, budget, Some(1_000_000_000))
            .map(|e| vec![e]),
        architecture.frontier(block, budget, None),
    ]
}

#[test]
fn logical_budget_too_small() {
    for result in all_entry_points(&counts(), &ErrorBudget::new(1e-30, 0.1, 0.0)) {
        assert!(matches!(
            result,
            Err(EstimationError::LogicalBudgetTooSmall)
        ));
    }
}

#[test]
/// The best factory of Table III has an error probability of 3.74e-14.
fn magic_state_budget_too_small() {
    for result in all_entry_points(&counts(), &ErrorBudget::new(0.1, 1e-30, 0.0)) {
        assert!(matches!(
            result,
            Err(EstimationError::MagicStateBudgetTooSmall)
        ));
    }
}

#[test]
fn algorithm_without_cost_has_no_resources() {
    for block in [GateCounts::new(10), GateCounts::new(10).with(Gate::H, 5)] {
        for result in all_entry_points(&block, &ErrorBudget::default()) {
            assert!(matches!(result, Err(EstimationError::NoResources)));
        }
    }
}

#[test]
fn algorithm_without_ccx_needs_no_factory() {
    let block = GateCounts::new(40).with(Gate::Cx, 1000);
    let budget = ErrorBudget::default();
    for result in all_entry_points(&block, &budget) {
        let estimates = result.expect("should estimate");
        assert!(!estimates.is_empty());
        for estimate in estimates {
            assert!(estimate.factory_parts.is_empty());
            assert_eq!(estimate.num_cycles, 2200);
            assert!(estimate.total_error() <= budget.logical);
        }
    }
}

#[test]
fn evaluate_checks_the_factories() {
    let architecture = RepetitionArchitecture::default();
    let cost = architecture.logical_cost(&counts());
    let factory = architecture
        .factories(MagicStateType::Toffoli)
        .expect("valid noise")
        .swap_remove(0);
    let parameter = CodeParameter::new(9, 10.0);

    assert!(matches!(
        architecture.evaluate(&cost, parameter.clone(), vec![]),
        Err(EstimationError::MissingFactory(MagicStateType::Toffoli))
    ));
    assert!(matches!(
        architecture.evaluate(&cost, parameter, vec![(factory.clone(), 1), (factory, 2)]),
        Err(EstimationError::DuplicateFactory(MagicStateType::Toffoli))
    ));
}
