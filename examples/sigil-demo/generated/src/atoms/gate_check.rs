// @sigil-node:gate_check
// Source: atoms/gate_check.rs
#![allow(dead_code, unused_imports)]
use axiom_zero::axiom_zero;
use crate::types::*;
use crate::externals::*;

#[axiom_zero(no_unsafe)]
pub fn threshold_gate(p: ProbabilityF64, thresh: ProbabilityF64) -> bool {
    p.0 >= thresh.0
}
