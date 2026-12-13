// @sigil-node:window_smooth
// Source: atoms/smooth.rs
#![allow(dead_code, unused_imports)]
use axiom_zero::axiom_zero;
use crate::types::*;
use crate::externals::*;

use axiom_zero::total_clamp_f64;

#[axiom_zero(no_unsafe)]
pub fn window_smooth(x: NormalizedF64) -> NormalizedF64 {
    NormalizedF64(total_clamp_f64(x.0 * 0.85, -1.0, 1.0))
}
