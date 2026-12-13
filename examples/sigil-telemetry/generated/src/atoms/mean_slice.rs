// @sigil-node:mean_slice
// Source: atoms/mean_slice.rs
#![allow(dead_code, unused_imports)]
use axiom_zero::axiom_zero;
use crate::types::*;
use crate::externals::*;

use axiom_zero::total_div_f64;

#[axiom_zero(no_unsafe)]
pub fn compute_mean(xs: &[f64]) -> RawF64 {
    let sum: f64 = xs.iter().copied().sum();
    RawF64(total_div_f64(sum, xs.len() as f64, 0.0))
}
