//! Numeric conversions between counts and floating point values.

/// Converts a count to `f64`. Counts above 2^53 lose precision.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn to_f64(value: u64) -> f64 {
    value as f64
}

/// Rounds a non-negative value up to the next integer.
///
/// # Panics
/// If `value` is negative, not finite, or too large for `u64`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn ceil_to_u64(value: f64) -> u64 {
    assert!(
        value.is_finite() && (0.0..=18_446_744_073_709_549_568.0).contains(&value),
        "{value} does not fit in u64"
    );
    value.ceil() as u64
}

/// Rounds a non-negative value to the nearest integer.
///
/// # Panics
/// If `value` is negative, not finite, or too large for `u64`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn round_to_u64(value: f64) -> u64 {
    assert!(
        value.is_finite() && (0.0..=18_446_744_073_709_549_568.0).contains(&value),
        "{value} does not fit in u64"
    );
    value.round() as u64
}
