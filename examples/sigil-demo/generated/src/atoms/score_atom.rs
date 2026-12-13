// @sigil-node:score_atom
// Source: atoms/score.rs
#![allow(dead_code, unused_imports)]
use axiom_zero::axiom_zero;
use crate::types::*;
use crate::externals::*;

use axiom_zero::total_clamp_f64;

#[axiom_zero(no_unsafe)]
pub fn compute_score(x: NormalizedF64) -> ProbabilityF64 {
    let p = 0.5 * (x.0 + 1.0);
    ProbabilityF64(total_clamp_f64(p, 0.0, 1.0))
}
