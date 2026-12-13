// @sigil-node:extract_samples
// Source: atoms/extract.rs
#![allow(dead_code, unused_imports)]
use axiom_zero::axiom_zero;
use crate::types::*;
use crate::externals::*;

#[axiom_zero(no_unsafe)]
pub fn extract_batch(batch: TelemetryBatch) -> (Vec<f64>, f64) {
    (batch.samples, batch.gain)
}
