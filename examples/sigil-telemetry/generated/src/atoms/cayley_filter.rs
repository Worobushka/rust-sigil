// @sigil-node:cayley_filter
// Source: atoms/cayley_bridge.rs
#![allow(dead_code, unused_imports)]
use axiom_zero::axiom_zero;
use crate::types::*;
use crate::externals::*;

#[axiom_zero(no_unsafe)]
pub fn apply_cayley(x: NormalizedF64) -> NormalizedF64 {
    math_ext_cayley_step(x)
}
