//! One short measurement configuration for every benchmark, so the full comparison finishes
//! in under a minute.

use std::time::Duration;

use criterion::Criterion;

/// Ten samples after a brief warm-up; enough to separate implementations that differ by
/// percent, not by fractions of one.
pub fn criterion() -> Criterion {
    Criterion::default()
        .sample_size(10)
        .warm_up_time(Duration::from_millis(100))
        .measurement_time(Duration::from_millis(400))
        .without_plots()
}
